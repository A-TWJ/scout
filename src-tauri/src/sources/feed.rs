//! Helpers over `feed-rs` shared by the RSS/Atom based sources.

use anyhow::{anyhow, Result};
use feed_rs::model::{Entry, Feed};

use super::util::{clean_abstract, clean_text, date_from_unix, join_authors};

pub fn parse_feed(what: &str, bytes: &[u8]) -> Result<Feed> {
    feed_rs::parser::parse(bytes).map_err(|e| anyhow!("{what}: not a valid RSS/Atom feed ({e})"))
}

pub fn feed_title(feed: &Feed) -> Option<String> {
    feed.title.as_ref().map(|t| clean_text(&t.content)).filter(|t| !t.is_empty())
}

pub fn entry_title(entry: &Entry) -> String {
    entry.title.as_ref().map(|t| clean_text(&t.content)).unwrap_or_default()
}

/// The entry's main link: rel="alternate" (or no rel) first, then any link.
pub fn entry_link(entry: &Entry) -> Option<String> {
    entry
        .links
        .iter()
        .find(|l| matches!(l.rel.as_deref(), None | Some("alternate")))
        .or_else(|| entry.links.first())
        .map(|l| l.href.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// Summary, else content, else media description; cleaned and capped.
pub fn entry_text(entry: &Entry) -> String {
    let raw = entry
        .summary
        .as_ref()
        .map(|t| t.content.as_str())
        .filter(|s| !s.trim().is_empty())
        .or_else(|| entry.content.as_ref().and_then(|c| c.body.as_deref()).filter(|s| !s.trim().is_empty()))
        .or_else(|| entry.media.iter().find_map(|m| m.description.as_ref().map(|d| d.content.as_str())))
        .unwrap_or_default();
    clean_abstract(raw)
}

pub fn entry_authors(entry: &Entry) -> String {
    join_authors(entry.authors.iter().filter_map(|p| p.name.clone()), 20)
}

/// Published date, else updated date, as YYYY-MM-DD.
pub fn entry_date(entry: &Entry) -> Option<String> {
    entry.published.as_ref().or(entry.updated.as_ref()).and_then(|d| date_from_unix(d.timestamp().as_second()))
}
