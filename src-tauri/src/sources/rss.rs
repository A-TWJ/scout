//! Generic RSS / Atom / JSON Feed subscriptions.

use anyhow::{bail, Result};
use feed_rs::model::Entry;
use serde_json::{json, Value};

use super::feed::{entry_authors, entry_date, entry_link, entry_text, entry_title, feed_title, parse_feed};
use super::util::{self, field, p_bool, p_list, truncate_chars, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "rss".into(),
        name: "RSS / Atom feeds".into(),
        description: "Any blog, journal, newsletter or site that publishes an RSS, Atom or JSON feed.".into(),
        category: "general".into(),
        uses_keywords: false,
        api_key: None,
        fields: vec![
            field("feeds", "Feed URLs", FieldKind::List)
                .required()
                .placeholder("https://example.com/feed.xml")
                .help(
                    "One feed URL per line. Most sites link their feed as \"RSS\" or expose /feed, /rss or /atom.xml.",
                )
                .default_value(json!([])),
            match_keywords_field(),
        ],
    }
}

/// The shared "only keep items matching the topic keywords" toggle.
pub fn match_keywords_field() -> crate::models::FieldSpec {
    field("matchKeywords", "Only items matching the topic keywords", FieldKind::Bool)
        .help("Keep only items whose title or summary contains at least one topic keyword. Useful for broad feeds.")
        .default_value(json!(false))
}

/// Applies the "matchKeywords" toggle to fetched items.
pub fn filter_by_keywords(ctx: &FetchCtx, params: &Value, items: Vec<NewItem>) -> Vec<NewItem> {
    if !p_bool(params, "matchKeywords", false) {
        return items;
    }
    let kws = util::keywords(ctx);
    if kws.is_empty() {
        (ctx.log)("Keyword filter is on but the topic has no keywords; keeping all items".into());
        return items;
    }
    items.into_iter().filter(|i| util::matches_any(&format!("{} {}", i.title, i.abstract_text), &kws)).collect()
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let feeds = p_list(params, "feeds");
    if feeds.is_empty() {
        bail!("RSS: add at least one feed URL");
    }
    let mut items = vec![];
    let mut failures = vec![];
    for url in &feeds {
        match fetch_one(ctx, url).await {
            Ok(got) => items.extend(got),
            Err(e) => {
                (ctx.log)(format!("{e}"));
                failures.push(e);
            }
        }
    }
    if failures.len() == feeds.len() {
        if let Some(e) = failures.into_iter().next() {
            return Err(e.context(format!("all {} feed(s) failed", feeds.len())));
        }
    }
    Ok(filter_by_keywords(ctx, params, items))
}

async fn fetch_one(ctx: &FetchCtx, url: &str) -> Result<Vec<NewItem>> {
    let what = format!("Feed {url}");
    let body = util::send_if_changed(&what, ctx, url).await?;
    let items = parse(&body, url)?;
    let label = items.first().map(|i| i.source_label.clone()).unwrap_or_else(|| url.to_string());
    (ctx.log)(format!("{label}: {} items", items.len()));
    Ok(items)
}

fn host_of(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()))
        .unwrap_or_else(|| url.to_string())
}

fn pdf_link(entry: &Entry, link: &str) -> Option<String> {
    let path = link.split(['?', '#']).next().unwrap_or_default();
    if path.to_ascii_lowercase().ends_with(".pdf") {
        return Some(link.to_string());
    }
    let link = entry
        .links
        .iter()
        .find(|l| l.media_type.as_deref().is_some_and(|m| m.eq_ignore_ascii_case("application/pdf")))
        .map(|l| l.href.clone());
    // RSS <enclosure type="application/pdf"> (e.g. the IACR ePrint feed).
    link.or_else(|| {
        entry
            .media
            .iter()
            .flat_map(|m| &m.content)
            .find(|c| c.content_type.as_ref().is_some_and(|t| t.to_string().eq_ignore_ascii_case("application/pdf")))
            .and_then(|c| c.url.as_ref().map(|u| u.to_string()))
    })
}

pub fn parse(body: &[u8], feed_url: &str) -> Result<Vec<NewItem>> {
    let feed = parse_feed(&format!("Feed {feed_url}"), body)?;
    let label = truncate_chars(&feed_title(&feed).unwrap_or_else(|| host_of(feed_url)), 60);
    let items = feed
        .entries
        .iter()
        .filter_map(|e| {
            let title = entry_title(e);
            if title.is_empty() {
                return None;
            }
            let link = entry_link(e);
            let external_id = match &link {
                Some(l) => util::known_id_from_url(l).unwrap_or_else(|| format!("rss:{l}")),
                None if !e.id.is_empty() => format!("rss:{feed_url}#{}", e.id),
                None => return None,
            };
            Some(NewItem {
                external_id,
                source_kind: "rss".into(),
                source_label: label.clone(),
                title,
                authors: entry_authors(e),
                abstract_text: entry_text(e),
                venue: label.clone(),
                pdf_url: link.as_deref().and_then(|l| pdf_link(e, l)),
                url: link.unwrap_or_else(|| feed_url.to_string()),
                published: entry_date(e),
            })
        })
        .collect();
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RSS: &str = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel>
  <title>Chips &amp; Cheese</title><link>https://chipsandcheese.com</link>
  <item>
    <title>Zen 5&#8217;s   <em>AVX-512</em></title>
    <link>https://chipsandcheese.com/p/zen5</link>
    <guid isPermaLink="false">123</guid>
    <dc:creator>Clam</dc:creator>
    <pubDate>Mon, 05 Aug 2024 12:00:00 +0000</pubDate>
    <description><![CDATA[<p>Deep dive into <b>Zen 5</b>.</p>]]></description>
  </item>
  <item>
    <title>A paper</title>
    <link>https://doi.org/10.1000/ABC</link>
    <pubDate>Sun, 04 Aug 2024 12:00:00 +0000</pubDate>
  </item>
  <item><title>Slides</title><link>https://example.com/slides.pdf?x=1</link></item>
  <item><title>Enclosed</title><link>https://eprint.iacr.org/2026/1834</link>
    <enclosure url="https://eprint.iacr.org/2026/1834.pdf" length="590539" type="application/pdf"/></item>
  <item><description>no title</description></item>
</channel></rss>"#;

    const ATOM: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom"><title>Example Blog</title><id>urn:x</id><updated>2024-08-01T00:00:00Z</updated>
  <entry><title type="html">Hello &lt;i&gt;world&lt;/i&gt;</title><id>urn:1</id>
    <link rel="alternate" href="https://example.com/hello"/><updated>2024-08-01T10:00:00Z</updated>
    <author><name>Jane</name></author><content type="html">&lt;p&gt;Body&lt;/p&gt;</content></entry>
</feed>"#;

    #[test]
    fn parses_rss() {
        let items = parse(RSS.as_bytes(), "https://chipsandcheese.com/feed").unwrap();
        assert_eq!(items.len(), 4);
        let a = &items[0];
        assert_eq!(a.source_label, "Chips & Cheese");
        assert_eq!(a.title, "Zen 5\u{2019}s AVX-512");
        assert_eq!(a.external_id, "rss:https://chipsandcheese.com/p/zen5");
        assert_eq!(a.abstract_text, "Deep dive into Zen 5.");
        assert_eq!(a.authors, "Clam");
        assert_eq!(a.published.as_deref(), Some("2024-08-05"));
        assert_eq!(items[1].external_id, "doi:10.1000/abc");
        assert_eq!(items[2].pdf_url.as_deref(), Some("https://example.com/slides.pdf?x=1"));
        assert_eq!(items[2].published, None);
        assert_eq!(items[3].pdf_url.as_deref(), Some("https://eprint.iacr.org/2026/1834.pdf"));
    }

    #[test]
    fn parses_atom() {
        let items = parse(ATOM.as_bytes(), "https://example.com/atom.xml").unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Hello world");
        assert_eq!(items[0].abstract_text, "Body");
        assert_eq!(items[0].url, "https://example.com/hello");
        assert_eq!(items[0].source_label, "Example Blog");
    }

    #[test]
    fn rejects_html() {
        assert!(parse(b"<html><body>Not a feed</body></html>", "https://x").is_err());
    }
}
