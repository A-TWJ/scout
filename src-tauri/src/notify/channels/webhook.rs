//! Generic HTTP webhook: Scout JSON or a custom body template.

use anyhow::{anyhow, bail, Result};
use reqwest::header::{HeaderMap, HeaderName, HeaderValue, CONTENT_TYPE};
use reqwest::Method;
use serde_json::{json, Value};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::params::{field, http_url, Params};
use crate::notify::{http, Message, MessageItem, NotifyCtx};

pub(crate) const KIND: &str = "webhook";

const FORMAT_SCOUT: &str = "scout-json";
const FORMAT_CUSTOM: &str = "custom";
const DEFAULT_TEMPLATE: &str = r#"{"text": "{title}\n\n{text}"}"#;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Webhook".into(),
        description: "Send an HTTP request to any URL: home automation, n8n, Zapier, your own server…".into(),
        fields: vec![
            field("url", "URL", FieldKind::Url).required().placeholder("https://example.com/hooks/scout").build(),
            field("method", "Method", FieldKind::Select)
                .default("POST")
                .options(&[("POST", "POST"), ("PUT", "PUT"), ("PATCH", "PATCH")])
                .build(),
            field("format", "Payload", FieldKind::Select)
                .default(FORMAT_SCOUT)
                .options(&[(FORMAT_SCOUT, "Scout JSON"), (FORMAT_CUSTOM, "Custom template")])
                .build(),
            field("template", "Body template", FieldKind::Textarea)
                .default(DEFAULT_TEMPLATE)
                .placeholder(DEFAULT_TEMPLATE)
                .help("Used with \"Custom template\". Placeholders: {title} {text} {markdown} {html} {url} {topic} {count} {items} {briefing}.")
                .build(),
            field("content_type", "Content type", FieldKind::Text)
                .default("application/json")
                .placeholder("application/json")
                .build(),
            field("headers", "Extra headers", FieldKind::List)
                .placeholder("X-Api-Key: abc123")
                .help("One \"Name: Value\" per line.")
                .build(),
            field("auth_header", "Auth header name", FieldKind::Text)
                .default("Authorization")
                .placeholder("Authorization")
                .build(),
            field("auth_value", "Auth header value", FieldKind::Password)
                .secret()
                .placeholder("Bearer eyJhbGciOi…")
                .help("Stored securely and sent in the auth header. Optional.")
                .build(),
        ],
        setup_help: r#"Scout sends one HTTP request per notification. Any 2xx response counts as success.

### Scout JSON
```json
{
  "source": "scout",
  "version": 1,
  "topic": "Battery Research",
  "title": "Scout · Battery Research: 2 new",
  "count": 2,
  "text": "plain-text body",
  "markdown": "Markdown body",
  "html": "HTML body (\n line breaks)",
  "url": "https://… (only for a single item, else null)",
  "briefing": "Short summary opening a digest, or empty",
  "items": [
    { "title": "…", "url": "…", "source": "arXiv", "value": 82, "risk": 15,
      "priority": "must-read", "tldr": "…", "published": "2025-01-31" }
  ]
}
```

### Custom template
Write the body yourself and insert placeholders: `{title}`, `{text}`, `{markdown}`, `{html}`, `{url}`, `{topic}`, `{count}`, `{items}` (the items as a JSON array) and `{briefing}` (the digest briefing as plain text, empty when there is none; `{text}` already starts with it).
When the content type contains `json`, values are JSON-escaped so they can go inside quotes, e.g.
`{"content": "{title}\n{text}"}`.

### Authentication
Put a secret such as `Bearer <token>` in **Auth header value**; it is kept in the system keychain. Other headers go in **Extra headers**, one `Name: Value` per line."#
            .into(),
    }
}

struct Config {
    url: String,
    method: Method,
    custom_template: Option<String>,
    content_type: String,
    headers: HeaderMap,
}

fn header_name(name: &str) -> Result<HeaderName> {
    HeaderName::from_bytes(name.trim().as_bytes())
        .map_err(|_| anyhow!("\"{}\" is not a valid header name", name.trim()))
}

fn header_value(name: &str, value: &str) -> Result<HeaderValue> {
    HeaderValue::from_str(value.trim())
        .map_err(|_| anyhow!("The value of header \"{name}\" contains invalid characters"))
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let url = http_url(&p.required("url", "URL")?, "Webhook URL")?;
        let method = match p.str_or("method", "POST").to_ascii_uppercase().as_str() {
            "POST" => Method::POST,
            "PUT" => Method::PUT,
            "PATCH" => Method::PATCH,
            other => bail!("Unsupported webhook method \"{other}\" (use POST, PUT or PATCH)"),
        };
        let custom_template = match p.str_or("format", FORMAT_SCOUT).as_str() {
            FORMAT_SCOUT => None,
            FORMAT_CUSTOM => Some(p.str_or("template", DEFAULT_TEMPLATE)),
            other => bail!("Unknown webhook payload format \"{other}\""),
        };
        let mut headers = HeaderMap::new();
        for line in p.lines("headers") {
            let Some((name, value)) = line.split_once(':') else {
                bail!("Header \"{line}\" must look like \"Name: Value\"");
            };
            headers.insert(header_name(name)?, header_value(name.trim(), value)?);
        }
        if let Some(secret) = p.secret("auth_value") {
            let name = p.str_or("auth_header", "Authorization");
            let mut value = header_value(&name, &secret)?;
            value.set_sensitive(true);
            headers.insert(header_name(&name)?, value);
        }
        Ok(Self { url, method, custom_template, content_type: p.str_or("content_type", "application/json"), headers })
    }
}

fn item_json(i: &MessageItem) -> Value {
    json!({
        "title": i.title,
        "url": i.url,
        "source": i.source,
        "value": i.value,
        "risk": i.risk,
        "priority": i.priority,
        "tldr": i.tldr,
        "published": i.published,
    })
}

fn scout_json(msg: &Message) -> Value {
    json!({
        "source": "scout",
        "version": 1,
        "topic": msg.topic,
        "title": msg.title,
        "count": msg.item_count,
        "text": msg.text,
        "markdown": msg.markdown,
        "html": msg.html,
        "url": msg.url,
        "briefing": msg.briefing,
        "items": msg.items.iter().map(item_json).collect::<Vec<_>>(),
    })
}

/// Escapes a value for use inside a JSON string literal (without the quotes).
fn json_inner(s: &str) -> String {
    let quoted = Value::String(s.to_string()).to_string();
    quoted[1..quoted.len() - 1].to_string()
}

fn render_custom(template: &str, msg: &Message, json_escape: bool) -> String {
    let esc = |s: &str| if json_escape { json_inner(s) } else { s.to_string() };
    let items = Value::Array(msg.items.iter().map(item_json).collect()).to_string();
    let url = msg.url.clone().unwrap_or_default();
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let value = after.find('}').and_then(|close| {
            let v = match &after[..close] {
                "title" => esc(&msg.title),
                "text" => esc(&msg.text),
                "markdown" => esc(&msg.markdown),
                "html" => esc(&msg.html),
                "url" => esc(&url),
                "topic" => esc(&msg.topic),
                "briefing" => esc(&msg.briefing),
                "count" => msg.item_count.to_string(),
                "items" => items.clone(),
                _ => return None,
            };
            Some((v, close))
        });
        match value {
            Some((v, close)) => {
                out.push_str(&v);
                rest = &after[close + 1..];
            }
            None => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Returns (content type, body).
fn payload(cfg: &Config, msg: &Message) -> (String, String) {
    match &cfg.custom_template {
        None => ("application/json".into(), scout_json(msg).to_string()),
        Some(t) => {
            let json_escape = cfg.content_type.to_ascii_lowercase().contains("json");
            (cfg.content_type.clone(), render_custom(t, msg, json_escape))
        }
    }
}

pub(crate) async fn send(ctx: &NotifyCtx, p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let (content_type, body) = payload(&cfg, msg);
    let req = ctx
        .http
        .request(cfg.method.clone(), &cfg.url)
        .headers(cfg.headers.clone())
        .header(CONTENT_TYPE, header_value("Content-Type", &content_type)?)
        .body(body);
    http::send("The webhook", req).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(params: Value, auth: Option<&str>) -> Result<Config> {
        let secrets: HashMap<String, String> =
            auth.map(|a| ("auth_value".to_string(), a.to_string())).into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    fn msg() -> Message {
        Message {
            title: "Scout \"T\"".into(),
            text: "line1\nline2".into(),
            topic: "T".into(),
            item_count: 1,
            url: Some("https://x".into()),
            items: vec![MessageItem { title: "A".into(), value: Some(80), ..Default::default() }],
            ..Default::default()
        }
    }

    #[test]
    fn scout_json_payload() {
        let c = cfg(json!({"url": "https://h.example.com/x"}), None).unwrap();
        let (ct, body) = payload(&c, &msg());
        assert_eq!(ct, "application/json");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["source"], "scout");
        assert_eq!(v["count"], 1);
        assert_eq!(v["url"], "https://x");
        assert_eq!(v["items"][0]["value"], 80);
        assert_eq!(v["items"][0]["risk"], Value::Null);
    }

    #[test]
    fn custom_json_template_escapes_values() {
        let c = cfg(json!({"url": "https://h", "format": "custom", "template": "{\"t\": \"{title}\", \"b\": \"{text}\", \"n\": {count}, \"i\": {items}, \"k\": \"{unknown}\"}"}), None).unwrap();
        let (_, body) = payload(&c, &msg());
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["t"], "Scout \"T\"");
        assert_eq!(v["b"], "line1\nline2");
        assert_eq!(v["n"], 1);
        assert_eq!(v["i"][0]["title"], "A");
        assert_eq!(v["k"], "{unknown}");
    }

    #[test]
    fn custom_plain_template_is_raw() {
        let c = cfg(
            json!({"url": "https://h", "format": "custom", "template": "{title}: {url}", "content_type": "text/plain"}),
            None,
        )
        .unwrap();
        assert_eq!(payload(&c, &msg()), ("text/plain".to_string(), "Scout \"T\": https://x".to_string()));
    }

    #[test]
    fn parses_headers_and_auth() {
        let c = cfg(
            json!({"url": "https://h", "method": "put", "headers": ["X-Key: a:b", "X-Other:  v "], "auth_header": "X-Token"}),
            Some("secret"),
        )
        .unwrap();
        assert_eq!(c.method, Method::PUT);
        assert_eq!(c.headers["x-key"], "a:b");
        assert_eq!(c.headers["x-other"], "v");
        assert_eq!(c.headers["x-token"], "secret");
        assert!(c.headers["x-token"].is_sensitive());
    }

    #[test]
    fn rejects_bad_config() {
        assert!(cfg(json!({"url": "https://h", "headers": ["NoColon"]}), None).is_err());
        assert!(cfg(json!({"url": "https://h", "headers": ["Bad Name: v"]}), None).is_err());
        assert!(cfg(json!({"url": "https://h", "method": "DELETE"}), None).is_err());
        assert!(cfg(json!({"url": "nope"}), None).is_err());
    }

    #[test]
    fn briefing_field_and_placeholder() {
        let mut m = msg();
        crate::notify::add_briefing(&mut m, "Say \"hi\"");
        let c = cfg(json!({"url": "https://h.example.com/x"}), None).unwrap();
        let v: Value = serde_json::from_str(&payload(&c, &m).1).unwrap();
        assert_eq!(v["briefing"], "Say \"hi\"");
        assert!(v["text"].as_str().unwrap().starts_with("Briefing\nSay \"hi\"\n\nline1"));
        let c =
            cfg(json!({"url": "https://h", "format": "custom", "template": "{\"b\": \"{briefing}\"}"}), None).unwrap();
        let v: Value = serde_json::from_str(&payload(&c, &m).1).unwrap();
        assert_eq!(v["b"], "Say \"hi\"");
        let v: Value =
            serde_json::from_str(&payload(&cfg(json!({"url": "https://h.example.com/x"}), None).unwrap(), &msg()).1)
                .unwrap();
        assert_eq!(v["briefing"], "");
    }
}
