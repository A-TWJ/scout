//! GitHub: repository search (REST API) and release feeds of followed repositories.

use anyhow::{bail, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use super::feed::{entry_authors, entry_date, entry_link, entry_text, entry_title, parse_feed};
use super::util::{self, clean_text, field, p_bool, p_list, p_str, p_u32, plain_text, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const SEARCH_API: &str = "https://api.github.com/search/repositories";
/// GitHub search allows at most five AND/OR/NOT operators per query.
const TERMS_PER_QUERY: usize = 6;
/// Search is limited to 10 requests per minute without a token (30 with one).
const MAX_SEARCH_QUERIES: usize = 3;

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "github".into(),
        name: "GitHub".into(),
        description: "New or recently active repositories matching the topic keywords, and new releases of \
                      repositories you follow."
            .into(),
        category: "code".into(),
        uses_keywords: true,
        api_key: util::key_info(
            "Optional. A personal access token raises the search limit from 10 to 30 requests per minute. A \
             fine-grained token with read-only access to public repositories and no extra permissions is enough.",
            "https://github.com/settings/personal-access-tokens/new",
        ),
        fields: vec![
            field("searchRepos", "Search repositories", FieldKind::Bool)
                .help("Find repositories whose name, description or topics match the keywords (or the query below).")
                .default_value(json!(true)),
            util::query_field(
                "vector database language:rust",
                "Overrides the topic keywords for the repository search. Accepts GitHub search qualifiers.",
            ),
            field("dateField", "Repositories that were", FieldKind::Select)
                .help("Match repositories created during the lookback window, or any repository with recent commits.")
                .default_value(json!("created"))
                .options(&[("created", "Created recently"), ("pushed", "Pushed to recently")]),
            field("minStars", "Minimum stars", FieldKind::Number)
                .placeholder("10")
                .help("Skip repositories with fewer stars.")
                .default_value(json!(5)),
            field("repos", "Follow releases of", FieldKind::List)
                .placeholder("owner/repo")
                .help("One repository per line (owner/repo or its GitHub URL). New releases are collected from each.")
                .default_value(json!([])),
        ],
    }
}

/// "https://github.com/owner/repo(.git)" or "owner/repo" -> "owner/repo".
fn normalize_repo(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('/').trim_end_matches(".git");
    let s = s.split_once("github.com/").map(|(_, r)| r).unwrap_or(s);
    let mut parts = s.split('/').filter(|p| !p.is_empty());
    let (owner, repo) = (parts.next()?, parts.next()?);
    let valid = |p: &str| p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    (valid(owner) && valid(repo)).then(|| format!("{owner}/{repo}"))
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let search = p_bool(params, "searchRepos", true);
    let repos: Vec<String> = p_list(params, "repos").iter().filter_map(|r| normalize_repo(r)).collect();
    if !search && repos.is_empty() {
        bail!("GitHub: turn on repository search or add repositories to follow");
    }
    let mut items = vec![];
    let mut errors = vec![];
    let mut attempts = 0;

    if search {
        attempts += 1;
        match search_repos(ctx, params).await {
            Ok(got) => items.extend(got),
            Err(e) => {
                (ctx.log)(format!("{e}"));
                errors.push(e);
            }
        }
    }
    for repo in &repos {
        attempts += 1;
        let url = format!("https://github.com/{repo}/releases.atom");
        let what = format!("GitHub releases of {repo}");
        let result = match util::send_bytes(&what, util::get(ctx, &url)).await {
            Ok(body) => parse_releases(&body, repo),
            Err(e) => Err(e),
        };
        match result {
            Ok(got) => {
                (ctx.log)(format!("{what}: {} releases", got.len()));
                items.extend(got);
            }
            Err(e) => {
                (ctx.log)(format!("{e}"));
                errors.push(e);
            }
        }
    }
    if errors.len() == attempts {
        if let Some(e) = errors.into_iter().next() {
            return Err(e);
        }
    }
    Ok(items)
}

async fn search_repos(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let pushed = p_str(params, "dateField") == "pushed";
    let date_field = if pushed { "pushed" } else { "created" };
    let qualifiers =
        format!("{date_field}:>={} stars:>={}", ctx.since.format("%Y-%m-%d"), p_u32(params, "minStars", 5));
    let own = p_str(params, "query");
    let queries: Vec<String> = if own.is_empty() {
        let kws = util::keywords(ctx);
        if kws.is_empty() {
            bail!("GitHub: no search terms. Add keywords to the topic or set a query");
        }
        kws.chunks(TERMS_PER_QUERY)
            .take(MAX_SEARCH_QUERIES)
            .map(|chunk| format!("{} {qualifiers}", util::quoted_or(chunk)))
            .collect()
    } else {
        vec![format!("{own} {qualifiers}")]
    };
    let per_page = ctx.max_results.clamp(1, 100).to_string();
    let sort = if pushed { "updated" } else { "stars" };
    let mut items = vec![];
    for q in &queries {
        let req = util::get(ctx, SEARCH_API)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .query(&[("q", q.as_str()), ("sort", sort), ("order", "desc"), ("per_page", per_page.as_str())]);
        let req = match util::api_key(ctx, "github") {
            Some(token) => req.bearer_auth(token),
            None => req,
        };
        let body = util::send_bytes("GitHub search", req).await?;
        let got = parse_search(&body, pushed)?;
        (ctx.log)(format!("GitHub search: {} repositories", got.len()));
        items.extend(got);
    }
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct SearchResponse {
    items: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Repo {
    full_name: String,
    html_url: String,
    description: Option<String>,
    stargazers_count: u64,
    language: Option<String>,
    topics: Vec<String>,
    created_at: Option<String>,
    pushed_at: Option<String>,
    owner: Option<Owner>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Owner {
    login: String,
}

pub fn parse_search(body: &[u8], by_pushed: bool) -> Result<Vec<NewItem>> {
    let resp: SearchResponse = util::parse_json("GitHub search", body)?;
    let items = resp
        .items
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Repo>(v).ok())
        .filter(|r| !r.full_name.is_empty() && !r.html_url.is_empty())
        .map(|r| {
            let mut facts = vec![format!("★ {}", r.stargazers_count)];
            if let Some(lang) = r.language.filter(|l| !l.is_empty()) {
                facts.push(lang);
            }
            if !r.topics.is_empty() {
                facts.push(format!("topics: {}", r.topics.join(", ")));
            }
            let description = plain_text(r.description.as_deref().unwrap_or_default());
            let facts = facts.join(" · ");
            let date = if by_pushed { r.pushed_at.or(r.created_at) } else { r.created_at };
            NewItem {
                external_id: format!("github:{}", r.full_name.to_lowercase()),
                source_kind: "github".into(),
                source_label: "GitHub".into(),
                title: clean_text(&r.full_name),
                authors: r.owner.map(|o| o.login).unwrap_or_default(),
                abstract_text: if description.is_empty() { facts } else { format!("{description}\n\n{facts}") },
                venue: "GitHub".into(),
                url: r.html_url,
                pdf_url: None,
                published: date.as_deref().and_then(util::parse_date),
            }
        })
        .collect();
    Ok(items)
}

pub fn parse_releases(body: &[u8], repo: &str) -> Result<Vec<NewItem>> {
    let feed = parse_feed(&format!("GitHub releases of {repo}"), body)?;
    let items = feed
        .entries
        .iter()
        .filter_map(|e| {
            let url = entry_link(e)?;
            let tag = url.split_once("/releases/tag/").map(|(_, t)| t.to_string()).unwrap_or_else(|| e.id.clone());
            let name = entry_title(e);
            let name = if name.is_empty() { tag.clone() } else { name };
            Some(NewItem {
                external_id: format!("ghrelease:{}@{tag}", repo.to_lowercase()),
                source_kind: "github".into(),
                source_label: repo.to_string(),
                title: format!("{repo} {name}"),
                authors: entry_authors(e),
                abstract_text: entry_text(e),
                venue: "GitHub release".into(),
                url,
                pdf_url: None,
                published: entry_date(e),
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = r#"{"total_count":2,"incomplete_results":false,"items":[
      {"id":1,"full_name":"Acme/Rocket","html_url":"https://github.com/Acme/Rocket","description":"A <fast> core",
       "stargazers_count":420,"language":"Scala","topics":["riscv","chisel"],
       "created_at":"2024-11-01T00:00:00Z","pushed_at":"2024-12-09T12:00:00Z","owner":{"login":"Acme"}},
      {"id":2,"full_name":"x/y","html_url":"https://github.com/x/y","description":null,"stargazers_count":5,
       "language":null,"topics":[],"created_at":"2024-11-02T00:00:00Z","pushed_at":null,"owner":null}
    ]}"#;

    const RELEASES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xml:lang="en-US">
  <id>tag:github.com,2008:https://github.com/acme/rocket/releases</id>
  <title>Release notes from rocket</title><updated>2024-12-01T00:00:00Z</updated>
  <entry>
    <id>tag:github.com,2008:Repository/1/v1.2.0</id><updated>2024-12-01T00:00:00Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/acme/rocket/releases/tag/v1.2.0"/>
    <title>Rocket 1.2</title>
    <content type="html">&lt;h2&gt;Changes&lt;/h2&gt;&lt;ul&gt;&lt;li&gt;Faster&lt;/li&gt;&lt;/ul&gt;</content>
    <author><name>alice</name></author>
  </entry>
</feed>"#;

    #[test]
    fn parses_search() {
        let items = parse_search(SEARCH.as_bytes(), true).unwrap();
        assert_eq!(items.len(), 2);
        let a = &items[0];
        assert_eq!(a.external_id, "github:acme/rocket");
        assert_eq!(a.published.as_deref(), Some("2024-12-09"));
        assert_eq!(a.abstract_text, "A <fast> core\n\n★ 420 · Scala · topics: riscv, chisel");
        assert_eq!(a.authors, "Acme");
        assert_eq!(items[1].published.as_deref(), Some("2024-11-02"));
        assert_eq!(items[1].abstract_text, "★ 5");
        let by_created = parse_search(SEARCH.as_bytes(), false).unwrap();
        assert_eq!(by_created[0].published.as_deref(), Some("2024-11-01"));
    }

    #[test]
    fn parses_releases() {
        let items = parse_releases(RELEASES.as_bytes(), "acme/rocket").unwrap();
        assert_eq!(items.len(), 1);
        let a = &items[0];
        assert_eq!(a.external_id, "ghrelease:acme/rocket@v1.2.0");
        assert_eq!(a.title, "acme/rocket Rocket 1.2");
        assert_eq!(a.abstract_text, "Changes Faster");
        assert_eq!(a.published.as_deref(), Some("2024-12-01"));
        assert_eq!(a.source_label, "acme/rocket");
    }

    #[test]
    fn normalizes_repos() {
        assert_eq!(normalize_repo("https://github.com/rust-lang/rust.git").as_deref(), Some("rust-lang/rust"));
        assert_eq!(normalize_repo("a/b").as_deref(), Some("a/b"));
        assert_eq!(normalize_repo("nope"), None);
    }
}
