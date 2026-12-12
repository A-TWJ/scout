//! Google News search results via its public RSS endpoint.

use anyhow::Result;
use serde_json::{json, Value};

use super::feed::{entry_date, entry_link, entry_text, entry_title, parse_feed};
use super::util::{self, field, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://news.google.com/rss/search";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "google_news".into(),
        name: "Google News".into(),
        description: "News articles from thousands of publishers, found with a Google News search for the topic keywords.".into(),
        category: "news".into(),
        uses_keywords: true,
        api_key: None,
        fields: vec![
            util::query_field(
                "\"solid-state battery\" (toyota OR quantumscape) -stock",
                "Leave empty to search for any of the topic keywords. Supports \"phrases\", OR, -exclusions and site:example.com.",
            ),
            field("language", "Language", FieldKind::Text)
                .placeholder("en-US")
                .help("Interface language code, e.g. en-US, en-GB, fr, de, es-419, pt-BR, ja.")
                .default_value(json!("en-US")),
            field("region", "Region", FieldKind::Text)
                .placeholder("US")
                .help("Two-letter country code of the edition, e.g. US, GB, FR, DE, IN, JP.")
                .default_value(json!("US")),
        ],
    }
}

/// The Google News edition params (hl, gl, ceid) for a language and region.
fn edition(language: &str, region: &str) -> (String, String, String) {
    let hl = if language.is_empty() { "en-US".to_string() } else { language.to_string() };
    let gl = if region.is_empty() { "US".to_string() } else { region.to_ascii_uppercase() };
    let lang = hl.split('-').next().unwrap_or("en").to_string();
    let ceid = format!("{gl}:{lang}");
    (hl, gl, ceid)
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let query = util::query_or_keywords(params, "query", ctx, util::quoted_or)?;
    let days = (chrono::Utc::now().date_naive() - ctx.since).num_days().max(1);
    let q = format!("{query} when:{days}d");
    let (hl, gl, ceid) = edition(&p_str(params, "language"), &p_str(params, "region"));
    let req = util::get(ctx, API).query(&[("q", q.as_str()), ("hl", &hl), ("gl", &gl), ("ceid", &ceid)]);
    let body = util::send_bytes("Google News", req).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("Google News: {} articles", items.len()));
    Ok(items)
}

/// Google News titles look like "Headline - Publisher".
fn split_publisher(title: &str) -> (String, Option<String>) {
    match title.rsplit_once(" - ") {
        Some((head, publisher)) if !head.trim().is_empty() && !publisher.trim().is_empty() => {
            (head.trim().to_string(), Some(publisher.trim().to_string()))
        }
        _ => (title.to_string(), None),
    }
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let feed = parse_feed("Google News", body)?;
    let items = feed
        .entries
        .iter()
        .filter_map(|e| {
            let (title, publisher) = split_publisher(&entry_title(e));
            let url = entry_link(e)?;
            if title.is_empty() {
                return None;
            }
            let id = if e.id.is_empty() { url.clone() } else { e.id.clone() };
            // The description usually just repeats the headline and publisher.
            let mut summary = entry_text(e);
            let redundant = format!("{title} {}", publisher.as_deref().unwrap_or_default());
            if summary.trim() == redundant.trim() || summary == title {
                summary.clear();
            }
            Some(NewItem {
                external_id: format!("gnews:{id}"),
                source_kind: "google_news".into(),
                source_label: publisher.clone().unwrap_or_else(|| "Google News".into()),
                title,
                authors: String::new(),
                abstract_text: summary,
                venue: publisher.unwrap_or_default(),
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

    const FIXTURE: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel>
<title>"risc-v" when:7d - Google News</title><link>https://news.google.com/</link>
<item>
  <title>SiFive unveils new core - The Register</title>
  <link>https://news.google.com/rss/articles/CBMiABC?oc=5</link>
  <guid isPermaLink="false">CBMiABC</guid>
  <pubDate>Tue, 10 Dec 2024 08:00:00 GMT</pubDate>
  <description>&lt;a href="https://news.google.com/rss/articles/CBMiABC?oc=5" target="_blank"&gt;SiFive unveils new core&lt;/a&gt;&amp;nbsp;&amp;nbsp;&lt;font color="#6f6f6f"&gt;The Register&lt;/font&gt;</description>
  <source url="https://www.theregister.com">The Register</source>
</item>
</channel></rss>"##;

    #[test]
    fn parses_feed() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 1);
        let a = &items[0];
        assert_eq!(a.title, "SiFive unveils new core");
        assert_eq!(a.source_label, "The Register");
        assert_eq!(a.external_id, "gnews:CBMiABC");
        assert_eq!(a.abstract_text, "");
        assert_eq!(a.published.as_deref(), Some("2024-12-10"));
    }

    #[test]
    fn builds_edition() {
        assert_eq!(edition("pt-BR", "br"), ("pt-BR".into(), "BR".into(), "BR:pt".into()));
        assert_eq!(edition("", ""), ("en-US".into(), "US".into(), "US:en".into()));
    }
}
