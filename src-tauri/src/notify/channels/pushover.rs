//! Pushover push notifications.

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape::truncate;
use crate::notify::params::{field, Params};
use crate::notify::render::{body_within, Format};
use crate::notify::{http, Message, NotifyCtx};

pub(crate) const KIND: &str = "pushover";

const API: &str = "https://api.pushover.net/1/messages.json";
const MAX_TITLE: usize = 250;
const MAX_MESSAGE: usize = 1024;
const MAX_URL: usize = 512;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Pushover".into(),
        description: "Push notifications to iOS, Android and desktop through Pushover.".into(),
        fields: vec![
            field("user_key", "User key", FieldKind::Password)
                .required()
                .secret()
                .placeholder("uQiRzpo4DXghDmr9QzzfQu27cmVRsG")
                .help("Your user key (or a group key), shown on the Pushover dashboard.")
                .build(),
            field("app_token", "Application token", FieldKind::Password)
                .required()
                .secret()
                .placeholder("azGDORePK8gMaC0QOYAMyEEuzJnyUi")
                .help("The API token of the application you created for Scout.")
                .build(),
            field("priority", "Priority", FieldKind::Select)
                .default("0")
                .options(&[
                    ("-2", "Lowest (no notification)"),
                    ("-1", "Low (quiet)"),
                    ("0", "Normal"),
                    ("1", "High (bypasses quiet hours)"),
                    ("2", "Emergency (repeats until acknowledged)"),
                ])
                .build(),
            field("device", "Device", FieldKind::Text)
                .placeholder("All devices")
                .help("Send to one device only (its name in Pushover). Leave empty for all devices.")
                .build(),
            field("html", "HTML formatting", FieldKind::Bool)
                .default(true)
                .help("Bold titles and clickable links.")
                .build(),
        ],
        setup_help: r#"[Pushover](https://pushover.net) delivers notifications to its apps (one-time purchase per platform after a free trial).

1. Sign in at <https://pushover.net>. Your **User Key** is shown at the top right of the dashboard; paste it into **User key**.
2. Scroll down to **Your Applications** and click **Create an Application/API Token**.
3. Name it "Scout", accept the terms and click **Create Application**.
4. Copy the **API Token/Key** and paste it into **Application token**.
5. Install the Pushover app on your phone or desktop and log in.

Emergency priority repeats every minute for up to an hour until you acknowledge it in the app."#
            .into(),
    }
}

struct Config {
    user: String,
    token: String,
    priority: i64,
    device: Option<String>,
    html: bool,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let priority = p.int("priority")?.unwrap_or(0);
        if !(-2..=2).contains(&priority) {
            bail!("Pushover priority must be between -2 and 2");
        }
        Ok(Self {
            user: p.required_secret("user_key", "User key")?,
            token: p.required_secret("app_token", "Application token")?,
            priority,
            device: p.str("device"),
            html: p.bool("html", true),
        })
    }
}

/// Keeps whole lines of `html` within `max` characters so tags are never cut in half.
fn fit_html(html: &str, max: usize) -> Option<String> {
    if html.chars().count() <= max {
        return Some(html.to_string());
    }
    let budget = max - 2;
    let mut out = String::new();
    for line in html.lines() {
        let needed = out.chars().count() + line.chars().count() + usize::from(!out.is_empty());
        if needed > budget {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(line);
    }
    let out = out.trim_end().to_string();
    (!out.is_empty()).then(|| format!("{out}\n…"))
}

fn payload(cfg: &Config, msg: &Message) -> Value {
    // Pushover understands b, i, u, a and font; drop the rest.
    let html = body_within(msg, Format::Html, MAX_MESSAGE).replace("<code>", "").replace("</code>", "");
    let fitted = if cfg.html { fit_html(&html, MAX_MESSAGE) } else { None };
    let (message, html_flag) = match fitted {
        Some(h) if !h.trim().is_empty() => (h, 1),
        _ => {
            let text = body_within(msg, Format::Text, MAX_MESSAGE);
            let text = if text.trim().is_empty() { &msg.title } else { &text };
            (truncate(text, MAX_MESSAGE), 0)
        }
    };
    let mut p = json!({
        "token": cfg.token,
        "user": cfg.user,
        "title": truncate(&msg.title, MAX_TITLE),
        "message": message,
        "html": html_flag,
        "priority": cfg.priority,
    });
    if cfg.priority == 2 {
        p["retry"] = json!(60);
        p["expire"] = json!(3600);
    }
    if let Some(device) = &cfg.device {
        p["device"] = json!(device);
    }
    if let Some(url) = msg.url.as_ref().filter(|u| u.len() <= MAX_URL) {
        p["url"] = json!(url);
        p["url_title"] = json!("Open");
    }
    p
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    http::send("Pushover", ctx.http.post(API).json(&payload(&cfg, msg))).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value) -> Config {
        let secrets: HashMap<String, String> =
            [("user_key", "u"), ("app_token", "a")].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        Config::from(&Params::new(&params, &secrets)).unwrap()
    }

    #[test]
    fn builds_html_payload() {
        let msg = Message {
            title: "T".into(),
            html: "<b>x</b>\n<code>V 1 · R 2</code>".into(),
            url: Some("https://u".into()),
            ..Default::default()
        };
        let p = payload(&cfg(json!({"priority": "2", "device": "phone"})), &msg);
        assert_eq!(p["message"], "<b>x</b>\nV 1 · R 2");
        assert_eq!(p["html"], 1);
        assert_eq!(p["priority"], 2);
        assert_eq!(p["retry"], 60);
        assert_eq!(p["device"], "phone");
        assert_eq!(p["url"], "https://u");
    }

    #[test]
    fn long_html_is_cut_at_lines() {
        let html = (0..100).map(|i| format!("<b>line {i}</b>")).collect::<Vec<_>>().join("\n");
        let msg = Message { title: "T".into(), html, ..Default::default() };
        let p = payload(&cfg(json!({})), &msg);
        let m = p["message"].as_str().unwrap();
        assert!(m.chars().count() <= MAX_MESSAGE);
        assert!(m.ends_with("</b>\n…"));
    }

    #[test]
    fn plain_mode_uses_text() {
        let msg = Message { title: "T".into(), text: "plain".into(), html: "<b>x</b>".into(), ..Default::default() };
        let p = payload(&cfg(json!({"html": false})), &msg);
        assert_eq!(p["message"], "plain");
        assert_eq!(p["html"], 0);
    }

    #[test]
    fn briefing_gives_way_to_the_items() {
        let items = (0..20).map(|i| format!("<b>item {i}</b>")).collect::<Vec<_>>().join("\n");
        let mut msg = Message { title: "T".into(), html: items.clone(), text: "plain".into(), ..Default::default() };
        crate::notify::add_briefing(&mut msg, &"a & b ".repeat(300));
        let p = payload(&cfg(json!({})), &msg);
        let m = p["message"].as_str().unwrap();
        assert!(m.chars().count() <= MAX_MESSAGE);
        assert!(m.starts_with("<b>Briefing</b>\na &amp; b") && m.ends_with(&items));
        let p = payload(&cfg(json!({"html": false})), &msg);
        assert!(p["message"].as_str().unwrap().starts_with("Briefing\na & b"));
    }
}
