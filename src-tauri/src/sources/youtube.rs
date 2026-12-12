//! YouTube channel uploads via the public `feeds/videos.xml` Atom feed.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{anyhow, bail, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::{json, Value};

use super::feed::{entry_date, entry_link, entry_text, entry_title, feed_title, parse_feed};
use super::rss::{filter_by_keywords, match_keywords_field};
use super::util::{self, field, p_list, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const FEED: &str = "https://www.youtube.com/feeds/videos.xml";

/// Handles resolved to channel ids during this session.
static HANDLE_CACHE: Lazy<Mutex<HashMap<String, String>>> = Lazy::new(|| Mutex::new(HashMap::new()));
static CHANNEL_ID_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^UC[A-Za-z0-9_-]{22}$").expect("valid regex"));
static PAGE_ID_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"(?:youtube\.com/channel/|"externalId":"|"channelId":")(UC[A-Za-z0-9_-]{22})"#).expect("valid regex")
});

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "youtube".into(),
        name: "YouTube".into(),
        description: "New videos from YouTube channels: talks, conference recordings, tutorials and news shows.".into(),
        category: "general".into(),
        uses_keywords: false,
        api_key: None,
        fields: vec![
            field("channels", "Channels", FieldKind::List)
                .required()
                .placeholder("@NASA")
                .help("One per line: a channel id (UC...), an @handle or a channel URL. Handles are resolved automatically.")
                .default_value(json!([])),
            match_keywords_field(),
        ],
    }
}

enum ChannelRef {
    Id(String),
    Handle(String),
}

fn parse_channel_ref(raw: &str) -> Option<ChannelRef> {
    let s = raw.trim().trim_end_matches('/');
    let s = s.split(['?', '#']).next().unwrap_or_default();
    if let Some((_, rest)) = s.split_once("/channel/") {
        let id = rest.split('/').next().unwrap_or_default();
        return CHANNEL_ID_RE.is_match(id).then(|| ChannelRef::Id(id.to_string()));
    }
    if CHANNEL_ID_RE.is_match(s) {
        return Some(ChannelRef::Id(s.to_string()));
    }
    let handle = s.rsplit_once("/@").map(|(_, h)| h).or_else(|| s.strip_prefix('@')).unwrap_or(s);
    let handle = handle.split('/').next().unwrap_or_default();
    let valid = !handle.is_empty() && handle.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'));
    valid.then(|| ChannelRef::Handle(handle.to_string()))
}

/// Finds the channel id in a channel page's HTML.
fn channel_id_from_page(html: &str) -> Option<String> {
    PAGE_ID_RE.captures(html).map(|c| c[1].to_string())
}

async fn resolve(ctx: &FetchCtx, channel: ChannelRef) -> Result<String> {
    let handle = match channel {
        ChannelRef::Id(id) => return Ok(id),
        ChannelRef::Handle(h) => h,
    };
    let key = handle.to_lowercase();
    let cached = HANDLE_CACHE.lock().ok().and_then(|c| c.get(&key).cloned());
    if let Some(id) = cached {
        return Ok(id);
    }
    let url = format!("https://www.youtube.com/@{handle}");
    // The SOCS cookie skips the EU consent interstitial.
    let req = util::get(ctx, &url).header("Cookie", "SOCS=CAI").header("Accept-Language", "en");
    let html = util::send_text(&format!("YouTube @{handle}"), req).await?;
    let id = channel_id_from_page(&html).ok_or_else(|| {
        anyhow!("YouTube: could not find the channel id for @{handle}; use the UC... channel id instead")
    })?;
    if let Ok(mut cache) = HANDLE_CACHE.lock() {
        cache.insert(key, id.clone());
    }
    Ok(id)
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let raw = p_list(params, "channels");
    if raw.is_empty() {
        bail!("YouTube: add at least one channel");
    }
    let mut items = vec![];
    let mut errors = vec![];
    for entry in &raw {
        let Some(channel) = parse_channel_ref(entry) else {
            let e = anyhow!("YouTube: \"{entry}\" is not a channel id, @handle or channel URL");
            (ctx.log)(format!("{e}"));
            errors.push(e);
            continue;
        };
        let result = async {
            let id = resolve(ctx, channel).await?;
            let body = util::send_bytes("YouTube", util::get(ctx, FEED).query(&[("channel_id", id.as_str())])).await?;
            parse(&body)
        }
        .await;
        match result {
            Ok(got) => {
                let name = got.first().map(|i| i.source_label.clone()).unwrap_or_else(|| entry.clone());
                (ctx.log)(format!("YouTube {name}: {} videos", got.len()));
                items.extend(got);
            }
            Err(e) => {
                (ctx.log)(format!("{e}"));
                errors.push(e);
            }
        }
    }
    if errors.len() == raw.len() {
        if let Some(e) = errors.into_iter().next() {
            return Err(e);
        }
    }
    Ok(filter_by_keywords(ctx, params, items))
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    let feed = parse_feed("YouTube", body)?;
    let channel = feed_title(&feed).unwrap_or_else(|| "YouTube".into());
    let items = feed
        .entries
        .iter()
        .filter_map(|e| {
            let video_id = e.id.strip_prefix("yt:video:").unwrap_or(&e.id).to_string();
            let title = entry_title(e);
            if video_id.is_empty() || title.is_empty() {
                return None;
            }
            let author = e.authors.first().and_then(|a| a.name.clone()).unwrap_or_else(|| channel.clone());
            Some(NewItem {
                external_id: format!("youtube:{video_id}"),
                source_kind: "youtube".into(),
                source_label: channel.clone(),
                title,
                authors: author,
                abstract_text: entry_text(e),
                venue: "YouTube".into(),
                url: entry_link(e).unwrap_or_else(|| format!("https://www.youtube.com/watch?v={video_id}")),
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

    const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <link rel="self" href="http://www.youtube.com/feeds/videos.xml?channel_id=UCabcdefghijklmnopqrstuv"/>
 <id>yt:channel:abcdefghijklmnopqrstuv</id>
 <yt:channelId>abcdefghijklmnopqrstuv</yt:channelId>
 <title>RISC-V International</title>
 <author><name>RISC-V International</name><uri>https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv</uri></author>
 <published>2015-01-01T00:00:00+00:00</published>
 <entry>
  <id>yt:video:dQw4w9WgXcQ</id>
  <yt:videoId>dQw4w9WgXcQ</yt:videoId>
  <title>Vector Extension Deep Dive</title>
  <link rel="alternate" href="https://www.youtube.com/watch?v=dQw4w9WgXcQ"/>
  <author><name>RISC-V International</name></author>
  <published>2024-12-01T15:00:00+00:00</published>
  <updated>2024-12-02T15:00:00+00:00</updated>
  <media:group>
   <media:title>Vector Extension Deep Dive</media:title>
   <media:content url="https://www.youtube.com/v/dQw4w9WgXcQ" type="application/x-shockwave-flash" width="640" height="390"/>
   <media:thumbnail url="https://i1.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg" width="480" height="360"/>
   <media:description>A talk about RVV 1.0.
Slides linked below.</media:description>
  </media:group>
 </entry>
</feed>"#;

    #[test]
    fn parses_feed() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 1);
        let a = &items[0];
        assert_eq!(a.external_id, "youtube:dQw4w9WgXcQ");
        assert_eq!(a.source_label, "RISC-V International");
        assert_eq!(a.abstract_text, "A talk about RVV 1.0. Slides linked below.");
        assert_eq!(a.url, "https://www.youtube.com/watch?v=dQw4w9WgXcQ");
        assert_eq!(a.published.as_deref(), Some("2024-12-01"));
    }

    #[test]
    fn parses_channel_refs() {
        let id = "UCabcdefghijklmnopqrstuv";
        assert!(matches!(parse_channel_ref(id), Some(ChannelRef::Id(x)) if x == id));
        assert!(
            matches!(parse_channel_ref(&format!("https://www.youtube.com/channel/{id}/videos")), Some(ChannelRef::Id(x)) if x == id)
        );
        assert!(matches!(parse_channel_ref("@Fireship"), Some(ChannelRef::Handle(h)) if h == "Fireship"));
        assert!(
            matches!(parse_channel_ref("https://www.youtube.com/@Fireship/videos"), Some(ChannelRef::Handle(h)) if h == "Fireship")
        );
        assert!(parse_channel_ref("bad handle!").is_none());
    }

    #[test]
    fn finds_channel_id_in_page() {
        let html =
            r#"<html><link rel="canonical" href="https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv"></html>"#;
        assert_eq!(channel_id_from_page(html).as_deref(), Some("UCabcdefghijklmnopqrstuv"));
        assert_eq!(channel_id_from_page("<html></html>"), None);
    }
}
