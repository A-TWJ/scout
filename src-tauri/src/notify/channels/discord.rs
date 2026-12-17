//! Discord channel webhooks with one embed per item.

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape::{self, truncate};
use crate::notify::params::{field, Params};
use crate::notify::render::{briefing_within, Format};
use crate::notify::{http, Message, MessageItem, NotifyCtx};

use super::score_color;

pub(crate) const KIND: &str = "discord";

const MAX_EMBEDS: usize = 10;
const MAX_TOTAL_EMBED_CHARS: usize = 6000;
const MAX_TITLE: usize = 256;
const MAX_DESCRIPTION: usize = 4096;
/// Per-item description budget, so a full digest stays under the 6000 character total.
const ITEM_DESCRIPTION: usize = 450;
const MAX_CONTENT: usize = 2000;
const MAX_USERNAME: usize = 80;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Discord".into(),
        description: "Rich embeds posted to a Discord channel through a webhook.".into(),
        fields: vec![
            field("webhook_url", "Webhook URL", FieldKind::Password)
                .required()
                .secret()
                .placeholder("https://discord.com/api/webhooks/…")
                .help("Treat it like a password: anyone with this URL can post to the channel.")
                .build(),
            field("username", "Bot name", FieldKind::Text)
                .placeholder("Scout")
                .help("Overrides the webhook's display name. Optional.")
                .build(),
        ],
        setup_help: r#"1. In Discord, open the server and hover the target channel, then click the gear icon (**Edit Channel**). You need the *Manage Webhooks* permission.
2. Go to **Integrations → Webhooks → New Webhook**.
3. Optionally rename it (e.g. "Scout") and give it an avatar.
4. Click **Copy Webhook URL** and paste it into **Webhook URL**.

Each item becomes an embed colored by its scores: green for high value, red for high risk. Up to 10 items are shown per message; the rest are counted in the message text."#
            .into(),
    }
}

struct Config {
    url: String,
    username: Option<String>,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let raw = p.required_secret("webhook_url", "Webhook URL")?;
        let mut url = match url::Url::parse(&raw) {
            Ok(u) if u.scheme() == "https" => u,
            _ => bail!("The Discord webhook URL must start with https://discord.com/api/webhooks/"),
        };
        // `wait=true` makes Discord report errors in the response body.
        url.query_pairs_mut().append_pair("wait", "true");
        Ok(Self { url: url.into(), username: p.str("username").map(|u| truncate(&u, MAX_USERNAME)) })
    }
}

fn item_embed(item: &MessageItem) -> Value {
    let mut meta = vec![format!("**{}**", item.badge())];
    if !item.source.is_empty() {
        meta.push(escape::markdown(&item.source));
    }
    if !item.priority.is_empty() {
        meta.push(escape::markdown(&item.priority));
    }
    let mut description = meta.join(" · ");
    if !item.tldr.is_empty() {
        description.push('\n');
        description.push_str(&escape::markdown(&item.tldr));
    }
    let mut embed = json!({
        "title": truncate(&item.title, MAX_TITLE),
        "description": truncate(&description, ITEM_DESCRIPTION),
        "color": score_color(item.value, item.risk),
    });
    if item.url.starts_with("http://") || item.url.starts_with("https://") {
        embed["url"] = json!(item.url);
    }
    embed
}

fn embed_chars(e: &Value) -> usize {
    ["title", "description"].iter().filter_map(|k| e.get(*k)?.as_str()).map(|s| s.chars().count()).sum()
}

fn payload(cfg: &Config, msg: &Message) -> Value {
    let mut embeds: Vec<Value> = if msg.items.is_empty() {
        vec![json!({
            "title": truncate(&msg.title, MAX_TITLE),
            "description": truncate(&msg.markdown, MAX_DESCRIPTION),
            "color": score_color(None, None),
        })]
    } else {
        msg.items.iter().take(MAX_EMBEDS).map(item_embed).collect()
    };
    while embeds.len() > 1 && embeds.iter().map(embed_chars).sum::<usize>() > MAX_TOTAL_EMBED_CHARS {
        embeds.pop();
    }
    let mut content = format!("**{}**", escape::markdown(&msg.title));
    let shown = if msg.items.is_empty() { 0 } else { embeds.len() };
    if msg.items.len() > shown {
        content.push_str(&format!("\nShowing {shown} of {} items.", msg.items.len()));
    }
    // With embeds, the briefing goes in the message text; without, the body already has it.
    if !msg.items.is_empty() {
        let room = MAX_CONTENT.saturating_sub(content.chars().count() + 2);
        let briefing = briefing_within(Format::Markdown, &msg.briefing, room);
        if !briefing.is_empty() {
            content.push_str("\n\n");
            content.push_str(&briefing);
        }
    }
    let mut body = json!({
        "content": truncate(&content, MAX_CONTENT),
        "embeds": embeds,
        "allowed_mentions": { "parse": [] },
    });
    if let Some(name) = &cfg.username {
        body["username"] = json!(name);
    }
    body
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    http::send("Discord", ctx.http.post(&cfg.url).json(&payload(&cfg, msg))).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg() -> Config {
        let secrets: HashMap<String, String> =
            [("webhook_url".to_string(), "https://discord.com/api/webhooks/1/abc".to_string())].into_iter().collect();
        Config::from(&Params::new(&json!({"username": "Scout"}), &secrets)).unwrap()
    }

    fn item(i: usize) -> MessageItem {
        MessageItem {
            title: format!("Item *{i}*"),
            url: "https://example.org".into(),
            source: "arXiv".into(),
            value: Some(85),
            risk: Some(10),
            tldr: "t".repeat(1000),
            ..Default::default()
        }
    }

    #[test]
    fn adds_wait_param() {
        assert_eq!(cfg().url, "https://discord.com/api/webhooks/1/abc?wait=true");
    }

    #[test]
    fn builds_item_embeds() {
        let msg = Message { title: "Scout · T: 1 new".into(), items: vec![item(1)], ..Default::default() };
        let p = payload(&cfg(), &msg);
        let e = &p["embeds"][0];
        assert_eq!(e["title"], "Item *1*");
        assert_eq!(e["url"], "https://example.org");
        assert_eq!(e["color"], 0x22C55E);
        assert!(e["description"].as_str().unwrap().starts_with("**V 85 · R 10** · arXiv\n"));
        assert!(e["description"].as_str().unwrap().chars().count() <= ITEM_DESCRIPTION);
        assert_eq!(p["username"], "Scout");
        assert_eq!(p["allowed_mentions"]["parse"], json!([]));
    }

    #[test]
    fn respects_embed_limits() {
        let msg = Message { title: "T".into(), items: (0..25).map(item).collect(), ..Default::default() };
        let p = payload(&cfg(), &msg);
        let embeds = p["embeds"].as_array().unwrap();
        assert!(embeds.len() <= MAX_EMBEDS);
        assert!(embeds.iter().map(embed_chars).sum::<usize>() <= MAX_TOTAL_EMBED_CHARS);
        assert!(p["content"].as_str().unwrap().contains(&format!("Showing {} of 25", embeds.len())));
    }

    #[test]
    fn plain_message_without_items() {
        let msg = Message { title: "Hello".into(), markdown: "body".into(), ..Default::default() };
        let p = payload(&cfg(), &msg);
        assert_eq!(p["embeds"][0]["description"], "body");
        assert_eq!(p["content"], "**Hello**");
    }

    #[test]
    fn briefing_goes_in_the_content_within_limits() {
        let mut msg = Message { title: "T".into(), items: (0..12).map(item).collect(), ..Default::default() };
        crate::notify::add_briefing(&mut msg, "Two *themes*: caches and predictors.\n- Read Item 1 first");
        let p = payload(&cfg(), &msg);
        let content = p["content"].as_str().unwrap();
        assert!(content.starts_with("**T**\nShowing "));
        assert!(content.ends_with("**Briefing**  \nTwo \\*themes\\*: caches and predictors.  \n- Read Item 1 first"));
        assert!(!p["embeds"][0]["description"].as_str().unwrap().contains("Briefing"));

        let mut long = Message { title: "T".into(), items: vec![item(1)], ..Default::default() };
        crate::notify::add_briefing(&mut long, &"word ".repeat(1000));
        let p = payload(&cfg(), &long);
        let content = p["content"].as_str().unwrap();
        assert!(content.chars().count() <= MAX_CONTENT && content.ends_with('…'));
        assert_eq!(p["embeds"].as_array().unwrap().len(), 1);
    }
}
