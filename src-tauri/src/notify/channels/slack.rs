//! Slack incoming webhooks with Block Kit sections.

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape::{self, truncate};
use crate::notify::params::{field, Params};
use crate::notify::{http, Message, MessageItem, NotifyCtx};

pub(crate) const KIND: &str = "slack";

const MAX_HEADER: usize = 150;
const MAX_SECTION: usize = 3000;
const MAX_FALLBACK: usize = 3000;
/// Slack allows 50 blocks; keep room for the header and a trailing context block.
const MAX_ITEM_BLOCKS: usize = 45;
const ITEM_TLDR: usize = 600;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Slack".into(),
        description: "Formatted messages in a Slack channel through an incoming webhook.".into(),
        fields: vec![field("webhook_url", "Webhook URL", FieldKind::Password)
            .required()
            .secret()
            .placeholder("https://hooks.slack.com/services/T000/B000/XXXX")
            .help("Each webhook posts to the channel chosen when it was created.")
            .build()],
        setup_help: r#"1. Go to <https://api.slack.com/apps> and click **Create New App → From scratch**. Name it "Scout" and pick your workspace.
2. In the app settings, open **Incoming Webhooks** and switch **Activate Incoming Webhooks** on.
3. Click **Add New Webhook to Workspace**, choose the channel, and click **Allow**.
4. Copy the webhook URL (`https://hooks.slack.com/services/…`) and paste it into **Webhook URL**.

To post to another channel, add another webhook and create a second Scout channel with it."#
            .into(),
    }
}

fn link(url: &str, text: &str) -> String {
    let url = url.replace('|', "%7C").replace('>', "%3E").replace('<', "%3C");
    format!("<{url}|{}>", escape::slack(text))
}

fn item_section(item: &MessageItem) -> Value {
    let title = if item.url.is_empty() { escape::slack(&item.title) } else { link(&item.url, &item.title) };
    let mut meta = vec![format!("`{}`", item.badge())];
    meta.extend([&item.source, &item.priority].into_iter().filter(|s| !s.is_empty()).map(|s| escape::slack(s)));
    let mut text = format!("*{title}*\n{}", meta.join(" · "));
    if !item.tldr.is_empty() {
        text.push('\n');
        text.push_str(&escape::slack(&truncate(&item.tldr, ITEM_TLDR)));
    }
    json!({ "type": "section", "text": { "type": "mrkdwn", "text": truncate(&text, MAX_SECTION) } })
}

fn payload(msg: &Message) -> Value {
    let mut blocks = vec![json!({
        "type": "header",
        "text": { "type": "plain_text", "text": truncate(&msg.title, MAX_HEADER), "emoji": true }
    })];
    if msg.items.is_empty() {
        if !msg.text.trim().is_empty() {
            blocks.push(json!({
                "type": "section",
                "text": { "type": "mrkdwn", "text": truncate(&escape::slack(&msg.text), MAX_SECTION) }
            }));
        }
    } else {
        if !msg.briefing.is_empty() {
            let text = format!("*Briefing*\n{}", escape::slack(&msg.briefing));
            blocks
                .push(json!({ "type": "section", "text": { "type": "mrkdwn", "text": truncate(&text, MAX_SECTION) } }));
        }
        blocks.extend(msg.items.iter().take(MAX_ITEM_BLOCKS).map(item_section));
        if msg.items.len() > MAX_ITEM_BLOCKS {
            blocks.push(json!({
                "type": "context",
                "elements": [{ "type": "mrkdwn", "text": format!("…and {} more", msg.items.len() - MAX_ITEM_BLOCKS) }]
            }));
        }
    }
    let fallback = if msg.text.is_empty() { msg.title.clone() } else { format!("{}\n{}", msg.title, msg.text) };
    json!({
        "text": truncate(&escape::slack(&fallback), MAX_FALLBACK),
        "blocks": blocks,
        "unfurl_links": false,
        "unfurl_media": false,
    })
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let url = p.required_secret("webhook_url", "Webhook URL")?;
    if !url.starts_with("https://") {
        bail!("The Slack webhook URL must start with https://hooks.slack.com/");
    }
    http::send("Slack", ctx.http.post(&url).json(&payload(msg))).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(title: &str) -> MessageItem {
        MessageItem {
            title: title.into(),
            url: "https://x.org/?a=1&b=2".into(),
            source: "HN".into(),
            value: Some(70),
            risk: Some(30),
            tldr: "a < b".into(),
            ..Default::default()
        }
    }

    #[test]
    fn builds_blocks_with_escaping() {
        let msg =
            Message {
                title: "Scout · T".into(), text: "x".into(), items: vec![item("A & <B>")], ..Default::default()
            };
        let p = payload(&msg);
        assert_eq!(p["blocks"][0]["type"], "header");
        let text = p["blocks"][1]["text"]["text"].as_str().unwrap();
        assert_eq!(text, "*<https://x.org/?a=1&b=2|A &amp; &lt;B&gt;>*\n`V 70 · R 30` · HN\na &lt; b");
        assert_eq!(p["text"], "Scout · T\nx");
    }

    #[test]
    fn caps_block_count() {
        let msg =
            Message { title: "T".into(), items: (0..60).map(|i| item(&i.to_string())).collect(), ..Default::default() };
        let blocks = payload(&msg)["blocks"].as_array().unwrap().clone();
        assert!(blocks.len() <= 50);
        assert_eq!(blocks.last().unwrap()["type"], "context");
    }

    #[test]
    fn briefing_is_a_section_before_the_items() {
        let mut msg = Message { title: "T".into(), items: vec![item("A"), item("B")], ..Default::default() };
        crate::notify::add_briefing(&mut msg, "A <b> & c\n- d");
        let p = payload(&msg);
        assert_eq!(p["blocks"][1]["text"]["text"], "*Briefing*\nA &lt;b&gt; &amp; c\n- d");
        assert!(p["blocks"][2]["text"]["text"].as_str().unwrap().starts_with("*<https://x.org"));
        assert!(p["text"].as_str().unwrap().starts_with("T\nBriefing\nA &lt;b&gt;"));
        let many = Message {
            briefing: "x".repeat(10_000),
            ..Message { items: (0..60).map(|i| item(&i.to_string())).collect(), ..Default::default() }
        };
        let blocks = payload(&many)["blocks"].as_array().unwrap().clone();
        assert!(blocks.len() <= 50);
        assert!(blocks[1]["text"]["text"].as_str().unwrap().chars().count() <= MAX_SECTION);
    }
}
