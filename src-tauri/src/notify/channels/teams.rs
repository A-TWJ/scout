//! Microsoft Teams through a Workflows (Power Automate) webhook posting an Adaptive Card.

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape::truncate;
use crate::notify::params::{field, Params};
use crate::notify::{http, Message, MessageItem, NotifyCtx};

pub(crate) const KIND: &str = "teams";

/// Teams cards are limited to about 28 KB; this keeps digests well inside it.
const MAX_ITEMS: usize = 20;
const ITEM_TLDR: usize = 500;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Microsoft Teams".into(),
        description: "An Adaptive Card posted to a Teams channel or chat by a Workflows webhook.".into(),
        fields: vec![field("webhook_url", "Workflow webhook URL", FieldKind::Password)
            .required()
            .secret()
            .placeholder("https://prod-00.westeurope.logic.azure.com:443/workflows/…")
            .help("The HTTP POST URL of the \"When a Teams webhook request is received\" trigger.")
            .build()],
        setup_help: r#"Microsoft retired Office 365 connectors, so Scout uses a **Workflows** webhook.

1. In Teams, open the channel (or chat), click **⋯ → Workflows**.
2. Search for the template **"Send webhook alerts to a channel"** (or "…to a chat") and select it.
3. Name it "Scout", sign in if asked, click **Next**, choose the team and channel, then **Add workflow**.
4. Copy the URL shown at the end and paste it into **Workflow webhook URL**.

You can find the URL again later in the Workflows app: open the flow, then the trigger step **When a Teams webhook request is received**.

The workflow posts as the account that created it. If the flow is turned off or its owner leaves, messages stop."#
            .into(),
    }
}

/// Square brackets would break the Markdown link syntax that Adaptive Cards understand.
fn card_text(s: &str) -> String {
    s.replace('[', "(").replace(']', ")")
}

fn item_container(item: &MessageItem, first: bool) -> Value {
    let title = if item.url.is_empty() {
        card_text(&item.title)
    } else {
        format!("[{}]({})", card_text(&item.title), item.url.replace(' ', "%20").replace(')', "%29"))
    };
    let meta: Vec<String> =
        [item.badge(), item.source.clone(), item.priority.clone()].into_iter().filter(|s| !s.is_empty()).collect();
    let mut body = vec![
        json!({ "type": "TextBlock", "text": title, "weight": "Bolder", "wrap": true }),
        json!({ "type": "TextBlock", "text": meta.join(" · "), "isSubtle": true, "size": "Small", "spacing": "None", "wrap": true }),
    ];
    if !item.tldr.is_empty() {
        body.push(json!({ "type": "TextBlock", "text": card_text(&truncate(&item.tldr, ITEM_TLDR)), "wrap": true, "spacing": "Small" }));
    }
    json!({ "type": "Container", "items": body, "separator": !first, "spacing": "Medium" })
}

fn card(msg: &Message) -> Value {
    let mut body = vec![json!({
        "type": "TextBlock", "text": card_text(&msg.title), "size": "Large", "weight": "Bolder", "wrap": true
    })];
    if msg.items.is_empty() {
        body.push(json!({ "type": "TextBlock", "text": card_text(&msg.text), "wrap": true }));
    } else {
        if !msg.briefing.is_empty() {
            body.push(json!({
                "type": "Container",
                "style": "emphasis",
                "items": [
                    { "type": "TextBlock", "text": "Briefing", "weight": "Bolder", "size": "Small", "wrap": true },
                    { "type": "TextBlock", "text": card_text(&msg.briefing), "wrap": true, "spacing": "Small" },
                ],
            }));
        }
        body.extend(msg.items.iter().take(MAX_ITEMS).enumerate().map(|(i, it)| item_container(it, i == 0)));
        if msg.items.len() > MAX_ITEMS {
            body.push(json!({
                "type": "TextBlock",
                "text": format!("…and {} more", msg.items.len() - MAX_ITEMS),
                "isSubtle": true,
                "wrap": true
            }));
        }
    }
    let mut card = json!({
        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
        "type": "AdaptiveCard",
        "version": "1.4",
        "msteams": { "width": "Full" },
        "body": body,
    });
    if let Some(url) = &msg.url {
        card["actions"] = json!([{ "type": "Action.OpenUrl", "title": "Open", "url": url }]);
    }
    card
}

fn payload(msg: &Message) -> Value {
    json!({
        "type": "message",
        "attachments": [{
            "contentType": "application/vnd.microsoft.card.adaptive",
            "contentUrl": null,
            "content": card(msg),
        }]
    })
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let url = p.required_secret("webhook_url", "Workflow webhook URL")?;
    if !url.starts_with("https://") {
        bail!("The Teams workflow URL must start with https://");
    }
    http::send("Microsoft Teams", ctx.http.post(&url).json(&payload(msg))).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_adaptive_card() {
        let item = MessageItem {
            title: "Paper [v2]".into(),
            url: "https://x.org/p".into(),
            value: Some(90),
            risk: Some(5),
            tldr: "tl".into(),
            ..Default::default()
        };
        let msg = Message {
            title: "Scout".into(),
            url: Some("https://x.org/p".into()),
            items: vec![item],
            ..Default::default()
        };
        let p = payload(&msg);
        let att = &p["attachments"][0];
        assert_eq!(att["contentType"], "application/vnd.microsoft.card.adaptive");
        let card = &att["content"];
        assert_eq!(card["type"], "AdaptiveCard");
        assert_eq!(card["body"][1]["items"][0]["text"], "[Paper (v2)](https://x.org/p)");
        assert_eq!(card["body"][1]["items"][1]["text"], "V 90 · R 5");
        assert_eq!(card["actions"][0]["url"], "https://x.org/p");
    }

    #[test]
    fn caps_items() {
        let msg = Message { title: "T".into(), items: vec![MessageItem::default(); 30], ..Default::default() };
        let body = card(&msg)["body"].as_array().unwrap().clone();
        assert_eq!(body.len(), 1 + MAX_ITEMS + 1);
        assert!(card(&msg).get("actions").is_none());
    }

    #[test]
    fn briefing_is_an_emphasis_container() {
        let mut msg = Message { title: "T".into(), items: vec![MessageItem::default(); 2], ..Default::default() };
        crate::notify::add_briefing(&mut msg, "See [this] first");
        let body = card(&msg)["body"].as_array().unwrap().clone();
        assert_eq!(body.len(), 1 + 1 + 2);
        assert_eq!(body[1]["style"], "emphasis");
        assert_eq!(body[1]["items"][0]["text"], "Briefing");
        assert_eq!(body[1]["items"][1]["text"], "See (this) first");
    }
}
