//! Matrix client-server API (`m.room.message` with HTML `formatted_body`).

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape;
use crate::notify::params::{base_url, field, Params};
use crate::notify::{http, Message, NotifyCtx};

pub(crate) const KIND: &str = "matrix";

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Matrix".into(),
        description: "Messages in a Matrix room (Element and other clients).".into(),
        fields: vec![
            field("homeserver", "Homeserver URL", FieldKind::Url)
                .required()
                .default("https://matrix-client.matrix.org")
                .placeholder("https://matrix.example.org")
                .help("The client API address of the account that sends the messages.")
                .build(),
            field("access_token", "Access token", FieldKind::Password)
                .required()
                .secret()
                .placeholder("syt_…")
                .build(),
            field("room_id", "Room", FieldKind::Text)
                .required()
                .placeholder("!AbCdEf:matrix.org or #scout:matrix.org")
                .help("The room ID (starts with !) or a public alias (starts with #).")
                .build(),
            field("notice", "Send as notice", FieldKind::Bool)
                .default(true)
                .help("Notices are the convention for bots: clients show them muted and other bots ignore them.")
                .build(),
        ],
        setup_help: r#"Using a separate bot account is recommended, but your own account works too.

1. Create (or sign in to) the sending account in [Element](https://app.element.io).
2. Get its access token: in Element open **Settings → Help & About → Advanced → Access Token** and copy it. Paste it into **Access token**.
   *Signing out of that Element session invalidates the token, so close the tab instead of signing out.*
3. Enter the account's **Homeserver URL** (for matrix.org accounts: `https://matrix-client.matrix.org`).
4. Create a room (or use an existing one), invite the sending account and accept the invite with it.
5. Find the room ID in Element under **Room settings → Advanced → Internal room ID** (looks like `!AbCdEf:matrix.org`) and paste it into **Room**. A public alias like `#scout:matrix.org` also works.

Messages to end-to-end encrypted rooms are not supported. Use an unencrypted room for Scout."#
            .into(),
    }
}

struct Config {
    homeserver: String,
    token: String,
    room: String,
    notice: bool,
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let room = p.required("room_id", "Room")?;
        if !(room.starts_with('!') || room.starts_with('#')) || !room.contains(':') {
            bail!("The Matrix room must be a room ID like !abc:server or an alias like #room:server");
        }
        Ok(Self {
            homeserver: base_url(&p.required("homeserver", "Homeserver URL")?, "Homeserver URL")?,
            token: p.required_secret("access_token", "Access token")?,
            room,
            notice: p.bool("notice", true),
        })
    }
}

fn payload(cfg: &Config, msg: &Message) -> Value {
    let body = if msg.text.is_empty() { msg.title.clone() } else { format!("{}\n\n{}", msg.title, msg.text) };
    let mut html = format!("<h4>{}</h4>", escape::html(&msg.title));
    if !msg.html.is_empty() {
        html.push_str(&escape::html_breaks(&msg.html));
    }
    json!({
        "msgtype": if cfg.notice { "m.notice" } else { "m.text" },
        "body": body,
        "format": "org.matrix.custom.html",
        "formatted_body": html,
    })
}

fn txn_id() -> String {
    format!("scout-{}-{}", chrono::Utc::now().timestamp_millis(), uuid::Uuid::new_v4().simple())
}

fn send_url(homeserver: &str, room_id: &str, txn: &str) -> String {
    format!(
        "{homeserver}/_matrix/client/v3/rooms/{}/send/m.room.message/{}",
        urlencoding::encode(room_id),
        urlencoding::encode(txn)
    )
}

async fn resolve_room(ctx: &NotifyCtx, cfg: &Config) -> Result<String> {
    if cfg.room.starts_with('!') {
        return Ok(cfg.room.clone());
    }
    let url = format!("{}/_matrix/client/v3/directory/room/{}", cfg.homeserver, urlencoding::encode(&cfg.room));
    let body = http::send("Matrix", ctx.http.get(url).bearer_auth(&cfg.token)).await?;
    serde_json::from_str::<Value>(&body)
        .ok()
        .and_then(|v| v.get("room_id")?.as_str().map(String::from))
        .ok_or_else(|| anyhow!("Matrix could not resolve the room alias {}", cfg.room))
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let room_id = resolve_room(ctx, &cfg).await?;
    let url = send_url(&cfg.homeserver, &room_id, &txn_id());
    http::send("Matrix", ctx.http.put(url).bearer_auth(&cfg.token).json(&payload(&cfg, msg))).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value) -> Result<Config> {
        let secrets: HashMap<String, String> = [("access_token".to_string(), "t".to_string())].into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    #[test]
    fn builds_formatted_message() {
        let c = cfg(json!({"homeserver": "https://m.org/", "room_id": "!r:m.org"})).unwrap();
        let msg = Message { title: "A<B".into(), text: "t".into(), html: "<b>x</b>\ny".into(), ..Default::default() };
        let p = payload(&c, &msg);
        assert_eq!(p["msgtype"], "m.notice");
        assert_eq!(p["body"], "A<B\n\nt");
        assert_eq!(p["format"], "org.matrix.custom.html");
        assert_eq!(p["formatted_body"], "<h4>A&lt;B</h4><b>x</b><br>\ny");
    }

    #[test]
    fn encodes_room_in_url() {
        assert_eq!(
            send_url("https://m.org", "!r:m.org", "scout-1"),
            "https://m.org/_matrix/client/v3/rooms/%21r%3Am.org/send/m.room.message/scout-1"
        );
        assert_ne!(txn_id(), txn_id());
    }

    #[test]
    fn validates_room() {
        assert!(cfg(json!({"homeserver": "https://m.org", "room_id": "room"})).is_err());
        assert!(cfg(json!({"homeserver": "https://m.org", "room_id": "#a:m.org", "notice": false})).is_ok());
    }
}
