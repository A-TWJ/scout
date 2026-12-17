//! ntfy push notifications (JSON publishing to the server root).

use anyhow::{bail, Result};
use base64::Engine;
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape::truncate;
use crate::notify::params::{base_url, field, Params};
use crate::notify::render::{body_within, Format};
use crate::notify::{http, Message, NotifyCtx};

pub(crate) const KIND: &str = "ntfy";

const DEFAULT_SERVER: &str = "https://ntfy.sh";
/// ntfy turns longer messages into attachments.
const MAX_MESSAGE_CHARS: usize = 3800;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "ntfy".into(),
        description: "Push notifications to your phone or desktop with ntfy (ntfy.sh or self-hosted).".into(),
        fields: vec![
            field("server", "Server", FieldKind::Url)
                .default(DEFAULT_SERVER)
                .placeholder(DEFAULT_SERVER)
                .build(),
            field("topic", "Topic", FieldKind::Text)
                .required()
                .placeholder("scout-7f3a9c2e")
                .help("On the public server anyone who knows the topic can read it, so pick something hard to guess.")
                .build(),
            field("token", "Access token", FieldKind::Password)
                .secret()
                .placeholder("tk_… or user:password")
                .help("Only for protected topics. An access token, or username:password.")
                .build(),
            field("priority", "Priority", FieldKind::Select)
                .default("3")
                .options(&[("1", "Min"), ("2", "Low"), ("3", "Default"), ("4", "High"), ("5", "Urgent")])
                .build(),
            field("tags", "Tags", FieldKind::List)
                .placeholder("mag")
                .help("Tags or emoji short codes shown with the notification, e.g. mag, books, warning.")
                .build(),
            field("markdown", "Markdown formatting", FieldKind::Bool)
                .default(true)
                .help("Rendered in the web app and desktop; the Android app shows plain text.")
                .build(),
            field("click", "Click URL", FieldKind::Url)
                .placeholder("Defaults to the item's link")
                .help("Opened when the notification is tapped. Single-item messages use the item's link if empty.")
                .build(),
        ],
        setup_help: r#"[ntfy](https://ntfy.sh) is a free, open-source push service. No account is needed on the public server.

1. Install the ntfy app ([Android](https://play.google.com/store/apps/details?id=io.heckel.ntfy), [iOS](https://apps.apple.com/app/ntfy/id1625396347)) or open <https://ntfy.sh/app> in a browser.
2. Tap **+ / Subscribe to topic** and enter a hard-to-guess topic name, e.g. `scout-7f3a9c2e`.
3. Enter the same name in **Topic** here. Leave **Server** as `https://ntfy.sh`, or use your own server's URL.
4. Send a test notification.

### Protected topics
If your server requires login (or you reserved the topic on ntfy.sh), create an access token in the web app under **Account → Access tokens** and paste it into **Access token**. `username:password` also works.

### Priority
*Urgent* bypasses Do Not Disturb on most phones; *Min* and *Low* stay silent."#
            .into(),
    }
}

struct Config {
    server: String,
    topic: String,
    auth: Option<String>,
    priority: i64,
    tags: Vec<String>,
    markdown: bool,
    click: Option<String>,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let server = base_url(&p.str_or("server", DEFAULT_SERVER), "ntfy server")?;
        let topic = p.required("topic", "Topic")?;
        if !topic.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') || topic.len() > 64 {
            bail!("The ntfy topic may only contain letters, digits, - and _ (up to 64 characters)");
        }
        let priority = p.int("priority")?.unwrap_or(3);
        if !(1..=5).contains(&priority) {
            bail!("ntfy priority must be between 1 and 5");
        }
        let auth = p.secret("token").map(|t| {
            if t.contains(':') && !t.starts_with("tk_") {
                format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(t))
            } else {
                format!("Bearer {t}")
            }
        });
        Ok(Self {
            server,
            topic,
            auth,
            priority,
            tags: p.list("tags"),
            markdown: p.bool("markdown", true),
            click: p.str("click"),
        })
    }
}

fn payload(cfg: &Config, msg: &Message) -> Value {
    let body = body_within(msg, if cfg.markdown { Format::Markdown } else { Format::Text }, MAX_MESSAGE_CHARS);
    let body = if body.trim().is_empty() { msg.title.clone() } else { truncate(&body, MAX_MESSAGE_CHARS) };
    let mut p = json!({
        "topic": cfg.topic,
        "title": msg.title,
        "message": body,
        "priority": cfg.priority,
        "markdown": cfg.markdown,
    });
    if !cfg.tags.is_empty() {
        p["tags"] = json!(cfg.tags);
    }
    if let Some(click) = cfg.click.as_ref().or(msg.url.as_ref()) {
        p["click"] = json!(click);
    }
    p
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let mut req = ctx.http.post(&cfg.server).json(&payload(&cfg, msg));
    if let Some(auth) = &cfg.auth {
        req = req.header(reqwest::header::AUTHORIZATION, auth);
    }
    http::send("ntfy", req).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value, token: Option<&str>) -> Result<Config> {
        let secrets: HashMap<String, String> =
            token.map(|t| ("token".to_string(), t.to_string())).into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    #[test]
    fn builds_payload() {
        let c = cfg(json!({"topic": "scout-1", "priority": "4", "tags": "mag, books"}), Some("tk_abc")).unwrap();
        assert_eq!(c.server, "https://ntfy.sh");
        assert_eq!(c.auth.as_deref(), Some("Bearer tk_abc"));
        let msg = Message {
            title: "T".into(),
            text: "plain".into(),
            markdown: "**md**".into(),
            url: Some("https://x".into()),
            ..Default::default()
        };
        let p = payload(&c, &msg);
        assert_eq!(p["topic"], "scout-1");
        assert_eq!(p["message"], "**md**");
        assert_eq!(p["markdown"], true);
        assert_eq!(p["priority"], 4);
        assert_eq!(p["tags"], json!(["mag", "books"]));
        assert_eq!(p["click"], "https://x");
    }

    #[test]
    fn plain_text_and_basic_auth() {
        let c = cfg(json!({"topic": "t", "markdown": false, "click": "https://c"}), Some("u:p")).unwrap();
        assert_eq!(c.auth.as_deref(), Some("Basic dTpw"));
        let p = payload(&c, &Message { title: "T".into(), text: "plain".into(), ..Default::default() });
        assert_eq!(p["message"], "plain");
        assert_eq!(p["click"], "https://c");
        assert!(p.get("tags").is_none());
    }

    #[test]
    fn rejects_bad_topic_and_priority() {
        assert!(cfg(json!({"topic": "a/b"}), None).is_err());
        assert!(cfg(json!({"topic": "a", "priority": 9}), None).is_err());
    }

    #[test]
    fn long_briefing_is_cut_before_the_items() {
        let c = cfg(json!({"topic": "t"}), None).unwrap();
        let items = "1. **Item**\n".repeat(200);
        let mut msg = Message { title: "T".into(), markdown: items.clone(), text: items.clone(), ..Default::default() };
        crate::notify::add_briefing(&mut msg, &"word ".repeat(1000));
        let p = payload(&c, &msg);
        let m = p["message"].as_str().unwrap();
        assert!(m.chars().count() <= MAX_MESSAGE_CHARS);
        assert!(m.starts_with("**Briefing**") && m.ends_with(&items));
    }
}
