//! Hacker News stories via the Algolia search API.

use anyhow::Result;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, p_str, p_u32, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://hn.algolia.com/api/v1/search_by_date";
/// Algolia has no OR operator, so each keyword is one request; cap them to stay polite.
const MAX_KEYWORD_QUERIES: usize = 10;

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "hackernews".into(),
        name: "Hacker News".into(),
        description: "Stories submitted to news.ycombinator.com that match the topic keywords.".into(),
        category: "community".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            util::query_field(
                "postgres",
                "Leave empty to run one search per topic keyword. All words of a query must match.",
            ),
            field("minPoints", "Minimum points", FieldKind::Number)
                .placeholder("10")
                .help("Skip stories with fewer upvotes. 0 keeps everything, including brand-new submissions.")
                .default_value(json!(5)),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let own = p_str(params, "query");
    let queries = if own.is_empty() {
        let kws = util::keywords(ctx);
        if kws.is_empty() {
            anyhow::bail!("Hacker News: no search terms. Add keywords to the topic or set a query");
        }
        if kws.len() > MAX_KEYWORD_QUERIES {
            (ctx.log)(format!("Hacker News: searching only the first {MAX_KEYWORD_QUERIES} keywords"));
        }
        kws.into_iter().take(MAX_KEYWORD_QUERIES).collect()
    } else {
        vec![own]
    };
    let since_ts = ctx.since.and_hms_opt(0, 0, 0).map(|d| d.and_utc().timestamp()).unwrap_or(0);
    let filters = format!("created_at_i>={since_ts},points>={}", p_u32(params, "minPoints", 5));
    let per_page = ctx.max_results.clamp(1, 200).to_string();

    let mut items = vec![];
    for q in &queries {
        let req = util::get(ctx, API).query(&[
            ("query", q.as_str()),
            ("tags", "story"),
            ("numericFilters", filters.as_str()),
            ("hitsPerPage", per_page.as_str()),
        ]);
        let body = util::send_bytes("Hacker News", req).await?;
        let got = parse(&body)?;
        (ctx.log)(format!("Hacker News: {} stories for \"{q}\"", got.len()));
        items.extend(got);
    }
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Response {
    hits: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Hit {
    #[serde(rename = "objectID")]
    object_id: String,
    title: Option<String>,
    url: Option<String>,
    author: Option<String>,
    points: Option<i64>,
    num_comments: Option<i64>,
    created_at_i: Option<i64>,
    story_text: Option<String>,
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let resp: Response = util::parse_json("Hacker News", body)?;
    let items = resp
        .hits
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Hit>(v).ok())
        .filter_map(|h| {
            let title = clean_text(h.title.as_deref().unwrap_or_default());
            if title.is_empty() || h.object_id.is_empty() {
                return None;
            }
            let discussion = format!("https://news.ycombinator.com/item?id={}", h.object_id);
            let url = h.url.filter(|u| !u.trim().is_empty()).unwrap_or_else(|| discussion.clone());
            let stats = format!(
                "{} points · {} comments · Discussion: {discussion}",
                h.points.unwrap_or(0),
                h.num_comments.unwrap_or(0)
            );
            let text = clean_abstract(h.story_text.as_deref().unwrap_or_default());
            let abstract_text = if text.is_empty() { stats } else { format!("{text}\n\n{stats}") };
            Some(NewItem {
                external_id: format!("hn:{}", h.object_id),
                source_kind: "hackernews".into(),
                source_label: "Hacker News".into(),
                title,
                authors: h.author.unwrap_or_default(),
                abstract_text,
                venue: "Hacker News".into(),
                pdf_url: util::arxiv_id_from_url(&url).map(|id| format!("https://arxiv.org/pdf/{id}")),
                url,
                published: h.created_at_i.and_then(util::date_from_unix),
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"hits":[
      {"objectID":"41000001","title":"Show HN: A RISC-V emulator","url":"https://github.com/x/emu","author":"pg",
       "points":120,"num_comments":45,"created_at_i":1733800000,"story_text":null},
      {"objectID":"41000002","title":"Ask HN: Best &amp; worst ISA?","url":null,"author":"dang",
       "points":null,"num_comments":3,"created_at_i":1733700000,"story_text":"<p>Curious what you think.</p>"},
      {"objectID":"41000003","title":"","url":"https://x"}
    ],"nbHits":3}"#;

    #[test]
    fn parses_hits() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].external_id, "hn:41000001");
        assert_eq!(items[0].url, "https://github.com/x/emu");
        assert_eq!(items[0].published.as_deref(), Some("2024-12-10"));
        assert!(items[0].abstract_text.starts_with("120 points · 45 comments"));
        assert_eq!(items[1].title, "Ask HN: Best & worst ISA?");
        assert_eq!(items[1].url, "https://news.ycombinator.com/item?id=41000002");
        assert!(items[1].abstract_text.starts_with("Curious what you think."));
    }
}
