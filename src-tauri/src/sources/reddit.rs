//! Reddit posts via the public Atom feeds (no OAuth needed).
//!
//! The feeds do not carry post scores or comment counts, so there is no minimum-score
//! filter; use the "top" listing to bias towards popular posts instead.

use std::time::Duration;

use anyhow::{bail, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

use super::feed::{entry_date, entry_link, entry_title, parse_feed};
use super::util::{self, clean_abstract, field, p_bool, p_list, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

/// Reddit throttles anonymous clients aggressively; space requests out.
const REQUEST_GAP: Duration = Duration::from_millis(3000);

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "reddit".into(),
        name: "Reddit".into(),
        description: "Best effort. Posts from subreddits, optionally filtered by a keyword search, read from \
                      Reddit's public feeds. Since 2026 Reddit blocks most automated access by apps without an \
                      approved API application, so this source often returns nothing; Scout retries on each scan."
            .into(),
        category: "community".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            field("subreddits", "Subreddits", FieldKind::List)
                .placeholder("hardware")
                .help("One subreddit per line, with or without the r/ prefix. Leave empty to search all of Reddit (requires keyword search).")
                .default_value(json!([])),
            field("searchKeywords", "Search for the topic keywords", FieldKind::Bool)
                .help("On: only posts matching the keywords (or the query below). Off: every new post in the subreddits.")
                .default_value(json!(false)),
            util::query_field(
                "postgres OR postgresql",
                "Overrides the topic keywords when keyword search is on. Supports OR, \"phrases\" and title:word.",
            ),
            field("sort", "Listing", FieldKind::Select)
                .help("Which posts to read when not searching. \"Top\" favors well-received posts within the lookback window.")
                .default_value(json!("new"))
                .options(&[("new", "New"), ("hot", "Hot"), ("top", "Top"), ("rising", "Rising")]),
        ],
    }
}

/// "r/Foo", "/r/foo/", "https://www.reddit.com/r/foo/" -> "foo"-style subreddit names.
fn normalize_subreddit(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('/');
    let s = s.rsplit_once("/r/").map(|(_, r)| r).unwrap_or(s);
    let s = s.trim_start_matches('/').trim_start_matches("r/");
    let name: String = s.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '+').collect();
    (!name.is_empty()).then_some(name)
}

/// Reddit's time-range parameter covering the lookback window.
fn time_range(days: i64) -> &'static str {
    match days {
        ..=1 => "day",
        2..=7 => "week",
        8..=31 => "month",
        32..=365 => "year",
        _ => "all",
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let subs: Vec<String> = p_list(params, "subreddits").iter().filter_map(|s| normalize_subreddit(s)).collect();
    let search = p_bool(params, "searchKeywords", false);
    let days = (chrono::Utc::now().date_naive() - ctx.since).num_days();
    let t = time_range(days);
    let limit = ctx.max_results.clamp(1, 100).to_string();

    let mut urls: Vec<(String, Vec<(&str, String)>)> = vec![];
    if search {
        let q = util::query_or_keywords(params, "query", ctx, util::quoted_or)?;
        let base = [("q", q), ("sort", "new".to_string()), ("t", t.to_string()), ("limit", limit.clone())];
        if subs.is_empty() {
            urls.push(("https://www.reddit.com/search.rss".into(), base.to_vec()));
        }
        for sub in &subs {
            let mut query = base.to_vec();
            query.push(("restrict_sr", "on".into()));
            urls.push((format!("https://www.reddit.com/r/{sub}/search.rss"), query));
        }
    } else {
        if subs.is_empty() {
            bail!("Reddit: add at least one subreddit, or turn on keyword search");
        }
        let sort = match p_str(params, "sort").as_str() {
            s @ ("hot" | "top" | "rising") => s.to_string(),
            _ => "new".to_string(),
        };
        for sub in &subs {
            let mut query = vec![("limit", limit.clone())];
            if sort == "top" {
                query.push(("t", t.to_string()));
            }
            urls.push((format!("https://www.reddit.com/r/{sub}/{sort}/.rss"), query));
        }
    }

    let mut items = vec![];
    let mut failures = 0;
    let mut last_err = None;
    for (i, (url, query)) in urls.iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(REQUEST_GAP).await;
        }
        let what = format!("Reddit {}", url.trim_start_matches("https://www.reddit.com/"));
        let result = match util::send_bytes(&what, util::get(ctx, url).query(query)).await {
            Ok(body) => parse(&body),
            // Reddit answers unauthenticated clients it is throttling with 403/404/429 pages.
            Err(e) if ["HTTP 403", "HTTP 404", "HTTP 429"].iter().any(|c| e.to_string().contains(c)) => {
                Err(anyhow::anyhow!(
                    "{what}: Reddit is limiting automated access right now; it will be retried on the next scan"
                ))
            }
            Err(e) => Err(e),
        };
        match result {
            Ok(got) => {
                (ctx.log)(format!("{what}: {} posts", got.len()));
                items.extend(got);
            }
            Err(e) => {
                (ctx.log)(format!("{e}"));
                failures += 1;
                last_err = Some(e);
            }
        }
    }
    if failures == urls.len() {
        if let Some(e) = last_err {
            return Err(e);
        }
    }
    Ok(items)
}

static LINK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"<a\s[^>]*?href="([^"]+)"[^>]*>\s*\[link\]\s*</a>"#).expect("valid regex"));
static FOOTER_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\s*submitted by\s+/u/\S+.*$").expect("valid regex"));

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let feed = parse_feed("Reddit", body)?;
    let items = feed
        .entries
        .iter()
        .filter_map(|e| {
            let title = entry_title(e);
            let url = entry_link(e)?;
            if title.is_empty() || e.id.is_empty() {
                return None;
            }
            let label = e
                .categories
                .first()
                .map(|c| match c.label.as_deref() {
                    Some(l) if l.starts_with("r/") => l.to_string(),
                    _ => format!("r/{}", c.term),
                })
                .unwrap_or_else(|| "Reddit".into());
            let html = e.content.as_ref().and_then(|c| c.body.clone()).unwrap_or_default();
            let external = LINK_RE
                .captures(&html)
                .map(|c| html_escape::decode_html_entities(&c[1]).into_owned())
                .filter(|l| !l.contains("reddit.com/") && !l.contains("redd.it/"));
            let mut text = FOOTER_RE.replace(&clean_abstract(&html), "").trim().to_string();
            if let Some(link) = &external {
                text = if text.is_empty() { format!("Link: {link}") } else { format!("{text}\n\nLink: {link}") };
            }
            let pdf_url = external.as_deref().and_then(|l| {
                util::arxiv_id_from_url(l)
                    .map(|id| format!("https://arxiv.org/pdf/{id}"))
                    .or_else(|| l.to_ascii_lowercase().ends_with(".pdf").then(|| l.to_string()))
            });
            Some(NewItem {
                external_id: format!("reddit:{}", e.id),
                source_kind: "reddit".into(),
                source_label: label.clone(),
                title,
                authors: e
                    .authors
                    .first()
                    .and_then(|a| a.name.as_deref())
                    .map(|n| n.trim_start_matches('/').to_string())
                    .unwrap_or_default(),
                abstract_text: text,
                venue: label,
                url,
                pdf_url,
                published: entry_date(e),
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/">
<category term="hardware" label="r/hardware"/><updated>2024-12-10T10:00:00+00:00</updated>
<id>/r/hardware/new/.rss</id><title>newest submissions : hardware</title>
<entry>
  <author><name>/u/someone</name><uri>https://www.reddit.com/user/someone</uri></author>
  <category term="hardware" label="r/hardware"/>
  <content type="html">&lt;table&gt; &lt;tr&gt;&lt;td&gt; &amp;#32; submitted by &amp;#32; &lt;a href="https://www.reddit.com/user/someone"&gt; /u/someone &lt;/a&gt; &lt;br/&gt; &lt;span&gt;&lt;a href="https://arxiv.org/abs/2412.00001v1"&gt;[link]&lt;/a&gt;&lt;/span&gt; &amp;#32; &lt;span&gt;&lt;a href="https://www.reddit.com/r/hardware/comments/1abc/x/"&gt;[comments]&lt;/a&gt;&lt;/span&gt; &lt;/td&gt;&lt;/tr&gt;&lt;/table&gt;</content>
  <id>t3_1abc</id>
  <link href="https://www.reddit.com/r/hardware/comments/1abc/new_riscv_paper/"/>
  <updated>2024-12-10T09:00:00+00:00</updated><published>2024-12-10T08:30:00+00:00</published>
  <title>New RISC-V paper</title>
</entry>
<entry>
  <author><name>/u/other</name></author>
  <category term="hardware" label="r/hardware"/>
  <content type="html">&lt;!-- SC_OFF --&gt;&lt;div class="md"&gt;&lt;p&gt;What do you think?&lt;/p&gt;&lt;/div&gt;&lt;!-- SC_ON --&gt; &amp;#32; submitted by &amp;#32; &lt;a href="https://www.reddit.com/user/other"&gt; /u/other &lt;/a&gt; &lt;br/&gt; &lt;span&gt;&lt;a href="https://www.reddit.com/r/hardware/comments/1abd/q/"&gt;[link]&lt;/a&gt;&lt;/span&gt;</content>
  <id>t3_1abd</id>
  <link href="https://www.reddit.com/r/hardware/comments/1abd/q/"/>
  <updated>2024-12-09T09:00:00+00:00</updated>
  <title>Discussion thread</title>
</entry>
</feed>"#;

    #[test]
    fn parses_atom() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 2);
        let a = &items[0];
        assert_eq!(a.external_id, "reddit:t3_1abc");
        assert_eq!(a.source_label, "r/hardware");
        assert_eq!(a.authors, "u/someone");
        assert_eq!(a.abstract_text, "Link: https://arxiv.org/abs/2412.00001v1");
        assert_eq!(a.pdf_url.as_deref(), Some("https://arxiv.org/pdf/2412.00001"));
        assert_eq!(a.published.as_deref(), Some("2024-12-10"));
        let b = &items[1];
        assert_eq!(b.abstract_text, "What do you think?");
        assert_eq!(b.pdf_url, None);
        assert_eq!(b.published.as_deref(), Some("2024-12-09"));
    }

    #[test]
    fn normalizes_subreddits() {
        assert_eq!(normalize_subreddit("r/Hardware").as_deref(), Some("Hardware"));
        assert_eq!(normalize_subreddit("https://www.reddit.com/r/RISCV/").as_deref(), Some("RISCV"));
        assert_eq!(normalize_subreddit("/r/a+b").as_deref(), Some("a+b"));
        assert_eq!(normalize_subreddit("  "), None);
        assert_eq!(time_range(14), "month");
    }
}
