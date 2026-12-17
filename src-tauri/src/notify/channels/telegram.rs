//! Telegram Bot API (`sendMessage` with HTML parse mode).

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape;
use crate::notify::http;
use crate::notify::params::{field, Params};
use crate::notify::{Message, NotifyCtx};

pub(crate) const KIND: &str = "telegram";

/// Telegram's maximum message length.
const MAX_CHARS: usize = 4096;
const API: &str = "https://api.telegram.org";

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Telegram".into(),
        description: "Messages from your own Telegram bot to a chat, group or channel.".into(),
        fields: vec![
            field("bot_token", "Bot token", FieldKind::Password)
                .required()
                .secret()
                .placeholder("123456789:AAH...")
                .help("The token @BotFather gave you when you created the bot.")
                .build(),
            field("chat_id", "Chat ID", FieldKind::Text)
                .required()
                .placeholder("123456789, -1001234567890 or @mychannel")
                .help("Your user id, a group id (negative) or a public channel's @username.")
                .build(),
            field("message_thread_id", "Topic (thread) ID", FieldKind::Number)
                .placeholder("Optional")
                .help("For forum groups with topics: the id of the topic to post into.")
                .build(),
            field("disable_preview", "Disable link previews", FieldKind::Bool)
                .default(true)
                .help("Keeps digests compact by not expanding the first link.")
                .build(),
            field("silent", "Send silently", FieldKind::Bool)
                .default(false)
                .help("Deliver without a notification sound.")
                .build(),
        ],
        setup_help: r#"### Create a bot
1. In Telegram, open a chat with **@BotFather** (the official bot, with a blue check mark).
2. Send `/newbot`, choose a display name and a username ending in `bot`.
3. BotFather replies with a **token** like `123456789:AAH...`. Paste it into **Bot token**.

### Find the chat ID
- **Direct messages**: send any message to your new bot first (bots cannot start a conversation). Then open `https://api.telegram.org/bot<TOKEN>/getUpdates` in a browser and look for `"chat":{"id":123456789`. That number is the chat ID. Alternatively, message **@userinfobot** to see your user id.
- **Group**: add the bot to the group, send a message there, then check `getUpdates` as above. Group ids are negative, e.g. `-1001234567890`. If nothing shows up, disable *Group Privacy* for the bot in BotFather (`/mybots → Bot Settings → Group Privacy`) or mention the bot in your message.
- **Channel**: add the bot as an **administrator** with permission to post. For public channels you can use `@channelname`; for private channels use the numeric id (starts with `-100`).

### Topics
In a forum group, open the topic and copy its link (`https://t.me/c/1234567890/42`): the last number (`42`) is the **Topic ID**.

Long digests are split automatically into several messages."#
            .into(),
    }
}

struct Config {
    token: String,
    chat_id: Value,
    thread_id: Option<i64>,
    disable_preview: bool,
    silent: bool,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let token = p.required_secret("bot_token", "Bot token")?;
        if !token.contains(':') || token.contains(char::is_whitespace) || token.contains('/') {
            bail!("The bot token looks wrong. It should look like 123456789:AAH... (copy it from @BotFather).");
        }
        let chat = p.required("chat_id", "Chat ID")?;
        let chat_id = chat.parse::<i64>().map(Value::from).unwrap_or(Value::String(chat));
        Ok(Self {
            token,
            chat_id,
            thread_id: p.int("message_thread_id")?.filter(|id| *id > 0),
            disable_preview: p.bool("disable_preview", true),
            silent: p.bool("silent", false),
        })
    }
}

/// The full HTML text: bold title, blank line, body.
fn message_html(msg: &Message) -> String {
    let title = format!("<b>{}</b>", escape::html(&msg.title));
    if msg.html.trim().is_empty() {
        title
    } else {
        format!("{title}\n\n{}", msg.html)
    }
}

fn payloads(cfg: &Config, msg: &Message) -> Vec<Value> {
    split_message(&message_html(msg), MAX_CHARS)
        .into_iter()
        .map(|text| {
            let mut body = json!({
                "chat_id": cfg.chat_id,
                "text": text,
                "parse_mode": "HTML",
                "link_preview_options": { "is_disabled": cfg.disable_preview },
                "disable_notification": cfg.silent,
            });
            if let Some(id) = cfg.thread_id {
                body["message_thread_id"] = json!(id);
            }
            body
        })
        .collect()
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let url = format!("{API}/bot{}/sendMessage", cfg.token);
    for body in payloads(&cfg, msg) {
        http::send("Telegram", ctx.http.post(&url).json(&body)).await?;
    }
    Ok(())
}

// ------------------------------------------------------------------ splitting

/// Telegram counts message length in UTF-16 code units.
fn len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Splits HTML text into chunks of at most `limit` characters, preferring item boundaries
/// (blank lines), then line breaks. Tags never straddle chunks because our HTML keeps every
/// element on one line; a single over-long line is reduced to plain text and cut.
pub(crate) fn split_message(text: &str, limit: usize) -> Vec<String> {
    pack(text.trim(), &["\n\n", "\n"], limit)
        .into_iter()
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect()
}

fn pack(text: &str, seps: &[&str], limit: usize) -> Vec<String> {
    if len(text) <= limit {
        return vec![text.to_string()];
    }
    let Some((sep, rest)) = seps.split_first() else {
        return hard_split(text, limit);
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    for part in text.split(sep) {
        for piece in pack(part, rest, limit) {
            if cur.is_empty() {
                cur = piece;
            } else if len(&cur) + len(sep) + len(&piece) <= limit {
                cur.push_str(sep);
                cur.push_str(&piece);
            } else {
                out.push(std::mem::replace(&mut cur, piece));
            }
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Strips tags and cuts the remaining text without breaking `&...;` entities.
fn hard_split(line: &str, limit: usize) -> Vec<String> {
    let mut plain = String::with_capacity(line.len());
    let mut in_tag = false;
    for c in line.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(c),
            _ => {}
        }
    }
    // Tokenize into entities and single characters.
    let mut units: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < plain.len() {
        let rest = &plain[i..];
        let unit_len = match rest.strip_prefix('&').and_then(|r| r.find(';')) {
            Some(semi) if semi <= 8 => semi + 2,
            _ => rest.chars().next().map(char::len_utf8).unwrap_or(1),
        };
        units.push(&plain[i..i + unit_len]);
        i += unit_len;
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    for unit in units {
        if !cur.is_empty() && len(&cur) + len(unit) > limit {
            out.push(std::mem::take(&mut cur));
        }
        cur.push_str(unit);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value) -> Result<Config> {
        let secrets: HashMap<String, String> = [("bot_token".to_string(), "123:abc".to_string())].into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    #[test]
    fn short_messages_are_one_chunk() {
        assert_eq!(split_message("hello\n\nworld", 4096), vec!["hello\n\nworld"]);
    }

    #[test]
    fn splits_at_item_boundaries() {
        let block = "x".repeat(40);
        let text = [block.as_str(); 5].join("\n\n");
        let chunks = split_message(&text, 100);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[0], format!("{block}\n\n{block}"));
        assert!(chunks.iter().all(|c| len(c) <= 100));
    }

    #[test]
    fn splits_long_blocks_by_line() {
        let line = "y".repeat(30);
        let text = [line.as_str(); 4].join("\n");
        let chunks = split_message(&text, 70);
        assert_eq!(chunks, vec![format!("{line}\n{line}"), format!("{line}\n{line}")]);
    }

    #[test]
    fn hard_split_keeps_entities_and_drops_tags() {
        let line = format!("<b>{}</b>", "a&amp;".repeat(10));
        let chunks = split_message(&line, 12);
        assert!(chunks.iter().all(|c| len(c) <= 12 && !c.contains('<')));
        assert!(chunks.iter().all(|c| c.matches('&').count() == c.matches("&amp;").count()));
        assert_eq!(chunks.concat(), "a&amp;".repeat(10));
    }

    #[test]
    fn counts_utf16_units() {
        let text = "😀".repeat(3);
        let chunks = split_message(&text, 4);
        assert_eq!(chunks, vec!["😀😀", "😀"]);
    }

    #[test]
    fn builds_payload() {
        let c = cfg(json!({"chat_id": "-100123", "message_thread_id": "42", "disable_preview": false})).unwrap();
        let msg = Message { title: "A & B".into(), html: "<b>x</b>".into(), ..Default::default() };
        let p = payloads(&c, &msg);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0]["chat_id"], json!(-100123));
        assert_eq!(p[0]["text"], "<b>A &amp; B</b>\n\n<b>x</b>");
        assert_eq!(p[0]["parse_mode"], "HTML");
        assert_eq!(p[0]["message_thread_id"], 42);
        assert_eq!(p[0]["link_preview_options"]["is_disabled"], false);
    }

    #[test]
    fn channel_usernames_stay_strings() {
        let c = cfg(json!({"chat_id": "@news"})).unwrap();
        let p = payloads(&c, &Message { title: "t".into(), ..Default::default() });
        assert_eq!(p[0]["chat_id"], "@news");
        assert!(p[0].get("message_thread_id").is_none());
        assert_eq!(p[0]["link_preview_options"]["is_disabled"], true);
    }

    #[test]
    fn rejects_bad_config() {
        assert!(cfg(json!({})).is_err());
        let secrets: HashMap<String, String> = [("bot_token".to_string(), "nocolon".to_string())].into_iter().collect();
        assert!(Config::from(&Params::new(&json!({"chat_id": "1"}), &secrets)).is_err());
    }

    #[test]
    fn briefing_follows_the_title() {
        let mut msg = Message { title: "T".into(), html: "<b>1.</b> item".into(), ..Default::default() };
        crate::notify::add_briefing(&mut msg, "x < y");
        assert_eq!(message_html(&msg), "<b>T</b>\n\n<b>Briefing</b>\nx &lt; y\n\n<b>1.</b> item");
    }
}
