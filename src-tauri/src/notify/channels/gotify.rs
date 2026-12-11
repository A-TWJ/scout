//! Gotify (self-hosted push server).

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::params::{base_url, field, Params};
use crate::notify::{http, Message, NotifyCtx};

pub(crate) const KIND: &str = "gotify";

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Gotify".into(),
        description: "Push notifications through your self-hosted Gotify server.".into(),
        fields: vec![
            field("server", "Server URL", FieldKind::Url)
                .required()
                .placeholder("https://gotify.example.com")
                .build(),
            field("token", "App token", FieldKind::Password)
                .required()
                .secret()
                .placeholder("AbCdEf123456789")
                .help("The token of a Gotify application (not a client token).")
                .build(),
            field("priority", "Priority", FieldKind::Number)
                .default(5)
                .placeholder("5")
                .help("0-10. The Android app shows a pop-up for 4-7 and plays a sound for 8 and above by default.")
                .build(),
            field("markdown", "Markdown formatting", FieldKind::Bool)
                .default(true)
                .help("Render the message as Markdown in the Gotify clients.")
                .build(),
        ],
        setup_help: r#"[Gotify](https://gotify.net) is a self-hosted push server.

1. Open your Gotify web UI and sign in.
2. Go to **Apps → Create Application**, name it "Scout" and save.
3. Click the eye icon next to the new app to reveal its **token**, and paste it into **App token**.
4. Enter your server's address in **Server URL** (e.g. `https://gotify.example.com`) and send a test.

Install the Gotify Android app (or another client) and log in to the same server to receive the notifications on your phone."#
            .into(),
    }
}

struct Config {
    server: String,
    token: String,
    priority: i64,
    markdown: bool,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let priority = p.int("priority")?.unwrap_or(5);
        if !(0..=10).contains(&priority) {
            bail!("Gotify priority must be between 0 and 10");
        }
        Ok(Self {
            server: base_url(&p.required("server", "Server URL")?, "Gotify server URL")?,
            token: p.required_secret("token", "App token")?,
            priority,
            markdown: p.bool("markdown", true),
        })
    }
}

fn payload(cfg: &Config, msg: &Message) -> Value {
    let body = if cfg.markdown { &msg.markdown } else { &msg.text };
    let body = if body.trim().is_empty() { &msg.title } else { body };
    let mut extras = json!({
        "client::display": { "contentType": if cfg.markdown { "text/markdown" } else { "text/plain" } }
    });
    if let Some(url) = &msg.url {
        extras["client::notification"] = json!({ "click": { "url": url } });
    }
    json!({ "title": msg.title, "message": body, "priority": cfg.priority, "extras": extras })
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let req =
        ctx.http.post(format!("{}/message", cfg.server)).header("X-Gotify-Key", &cfg.token).json(&payload(&cfg, msg));
    http::send("Gotify", req).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value) -> Result<Config> {
        let secrets: HashMap<String, String> = [("token".to_string(), "tok".to_string())].into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    #[test]
    fn builds_markdown_payload_with_click() {
        let c = cfg(json!({"server": "https://g.example.com/"})).unwrap();
        assert_eq!(c.server, "https://g.example.com");
        let msg = Message {
            title: "T".into(),
            markdown: "**x**".into(),
            url: Some("https://u".into()),
            ..Default::default()
        };
        let p = payload(&c, &msg);
        assert_eq!(p["message"], "**x**");
        assert_eq!(p["priority"], 5);
        assert_eq!(p["extras"]["client::display"]["contentType"], "text/markdown");
        assert_eq!(p["extras"]["client::notification"]["click"]["url"], "https://u");
    }

    #[test]
    fn plain_text_mode_and_validation() {
        let c = cfg(json!({"server": "https://g", "markdown": false, "priority": 8})).unwrap();
        let p = payload(&c, &Message { title: "T".into(), text: "plain".into(), ..Default::default() });
        assert_eq!(p["message"], "plain");
        assert_eq!(p["extras"]["client::display"]["contentType"], "text/plain");
        assert!(p["extras"].get("client::notification").is_none());
        assert!(cfg(json!({"server": "https://g", "priority": 11})).is_err());
        assert!(cfg(json!({})).is_err());
    }
}
