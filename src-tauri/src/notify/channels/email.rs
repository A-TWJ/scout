//! Email over SMTP (multipart plain text + HTML) with lettre.

use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Tokio1Executor};

use crate::models::{ChannelInfo, FieldKind};
use crate::notify::escape;
use crate::notify::params::{field, Params};
use crate::notify::Message;

pub(crate) const KIND: &str = "email";

const SMTP_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Email".into(),
        description: "Send notifications by email through any SMTP server.".into(),
        fields: vec![
            field("host", "SMTP server", FieldKind::Text)
                .required()
                .placeholder("smtp.gmail.com")
                .build(),
            field("security", "Security", FieldKind::Select)
                .default("starttls")
                .options(&[
                    ("starttls", "STARTTLS (usually port 587)"),
                    ("tls", "TLS / SSL (usually port 465)"),
                    ("none", "None (unencrypted, local servers only)"),
                ])
                .build(),
            field("port", "Port", FieldKind::Number)
                .placeholder("587")
                .help("Leave empty for the usual port of the chosen security mode.")
                .build(),
            field("username", "Username", FieldKind::Text)
                .placeholder("you@example.com")
                .help("Usually your full email address. Leave empty if the server needs no login.")
                .build(),
            field("password", "Password", FieldKind::Password)
                .secret()
                .help("For Gmail, iCloud, Outlook and Yahoo, use an app password, not your account password.")
                .build(),
            field("from", "From", FieldKind::Text)
                .placeholder("Scout <you@example.com>")
                .help("Sender address. Defaults to the username.")
                .build(),
            field("to", "To", FieldKind::List)
                .required()
                .placeholder("you@example.com")
                .help("One or more recipient addresses.")
                .build(),
        ],
        setup_help: r#"Scout sends email through an SMTP server you already have access to.

| Provider | Server | Security | Port |
|---|---|---|---|
| Gmail | `smtp.gmail.com` | STARTTLS | 587 |
| Outlook / Microsoft 365 | `smtp.office365.com` | STARTTLS | 587 |
| iCloud | `smtp.mail.me.com` | STARTTLS | 587 |
| Yahoo | `smtp.mail.yahoo.com` | TLS | 465 |
| Fastmail | `smtp.fastmail.com` | TLS | 465 |

### Steps
1. Enter the **SMTP server**, pick the **Security** mode and leave **Port** empty to use the usual one.
2. Enter your **Username** (normally your email address) and **Password**.
3. Add one or more **To** addresses and send a test.

### App passwords
Most providers block plain account passwords for SMTP:
- **Gmail**: turn on 2-Step Verification, then create one at <https://myaccount.google.com/apppasswords>.
- **iCloud**: <https://appleid.apple.com> → *Sign-In and Security → App-Specific Passwords*.
- **Yahoo**: *Account security → Generate app password*.
- **Microsoft 365**: SMTP AUTH must be enabled for the mailbox by an administrator.

Transactional services such as Mailgun, SendGrid, Postmark or Amazon SES also work: use the SMTP credentials they provide."#
            .into(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Security {
    StartTls,
    Tls,
    None,
}

impl Security {
    fn parse(s: &str) -> Result<Self> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "starttls" | "" => Security::StartTls,
            "tls" | "ssl" => Security::Tls,
            "none" => Security::None,
            other => bail!("Unknown email security mode \"{other}\" (use starttls, tls or none)"),
        })
    }

    fn default_port(self) -> u16 {
        match self {
            Security::StartTls => 587,
            Security::Tls => 465,
            Security::None => 25,
        }
    }
}

struct Config {
    host: String,
    port: u16,
    security: Security,
    credentials: Option<(String, String)>,
    from: Mailbox,
    to: Vec<Mailbox>,
}

fn mailbox(s: &str, label: &str) -> Result<Mailbox> {
    s.parse::<Mailbox>().map_err(|e| anyhow!("{label} \"{s}\" is not a valid email address ({e})"))
}

impl Config {
    fn from(p: &Params) -> Result<Self> {
        let host = p.required("host", "SMTP server")?;
        if host.contains("://") || host.contains(char::is_whitespace) {
            bail!("SMTP server must be a host name like smtp.example.com, without http:// or spaces");
        }
        let security = Security::parse(&p.str_or("security", "starttls"))?;
        let port = match p.int("port")? {
            None | Some(0) => security.default_port(),
            Some(n) => u16::try_from(n).map_err(|_| anyhow!("Port {n} is out of range"))?,
        };
        let username = p.str("username");
        let credentials = match username.clone() {
            Some(user) => {
                let pass = p.required_secret("password", "SMTP password")?;
                Some((user, pass))
            }
            None => None,
        };
        let from_raw = match p.str("from").or(username) {
            Some(f) => f,
            None => bail!("Set a From address (or a username that is an email address)"),
        };
        let from = mailbox(&from_raw, "From address")?;
        let to = p.list("to").iter().map(|t| mailbox(t, "Recipient")).collect::<Result<Vec<_>>>()?;
        if to.is_empty() {
            bail!("Add at least one recipient address");
        }
        Ok(Self { host, port, security, credentials, from, to })
    }
}

fn text_body(msg: &Message) -> String {
    let mut out = format!("{}\n\n", msg.title);
    if !msg.text.is_empty() {
        out.push_str(&msg.text);
        out.push_str("\n\n");
    }
    out.push_str("-- \nSent by Scout\n");
    out
}

fn html_body(msg: &Message) -> String {
    format!(
        r#"<!DOCTYPE html>
<html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<style>a{{color:#4f46e5}} code{{font-family:ui-monospace,Menlo,Consolas,monospace;font-size:12px;background:#eef2ff;color:#3730a3;padding:1px 5px;border-radius:4px}}</style>
</head>
<body style="margin:0;padding:24px;background:#f4f4f5;font-family:-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;color:#18181b">
<div style="max-width:640px;margin:0 auto;background:#ffffff;border:1px solid #e4e4e7;border-radius:12px;padding:24px">
<h2 style="margin:0 0 16px;font-size:18px;line-height:1.3">{title}</h2>
<div style="font-size:14px;line-height:1.6">{body}</div>
</div>
<p style="text-align:center;color:#a1a1aa;font-size:12px;margin-top:16px">Sent by Scout</p>
</body></html>"#,
        title = escape::html(&msg.title),
        body = escape::html_breaks(&msg.html),
    )
}

fn build_email(cfg: &Config, msg: &Message) -> Result<lettre::Message> {
    let mut builder = lettre::Message::builder().from(cfg.from.clone()).subject(msg.title.clone());
    for to in &cfg.to {
        builder = builder.to(to.clone());
    }
    builder
        .multipart(MultiPart::alternative_plain_html(text_body(msg), html_body(msg)))
        .context("Could not build the email")
}

pub(crate) async fn send(p: &Params<'_>, msg: &Message) -> Result<()> {
    let cfg = Config::from(p)?;
    let email = build_email(&cfg, msg)?;
    let builder = match cfg.security {
        Security::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(&cfg.host),
        Security::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&cfg.host),
        Security::None => Ok(AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&cfg.host)),
    }
    .map_err(|e| anyhow!("Invalid SMTP server \"{}\": {e}", cfg.host))?;
    let mut builder = builder.port(cfg.port).timeout(Some(SMTP_TIMEOUT));
    if let Some((user, pass)) = &cfg.credentials {
        builder = builder.credentials(Credentials::new(user.clone(), pass.clone()));
    }
    let transport = builder.build();
    match tokio::time::timeout(SMTP_TIMEOUT * 2, transport.send(email)).await {
        Ok(Ok(_)) => Ok(()),
        Ok(Err(e)) => Err(smtp_error(&cfg, &e)),
        Err(_) => bail!("The SMTP server {}:{} did not answer in time", cfg.host, cfg.port),
    }
}

fn smtp_error(cfg: &Config, e: &lettre::transport::smtp::Error) -> anyhow::Error {
    let hint = if e.is_permanent() && e.status().is_some_and(|c| c.to_string().starts_with("535")) {
        " Check the username and password (many providers require an app password)."
    } else if e.is_tls() {
        " Check the security mode and port."
    } else {
        ""
    };
    anyhow!("Sending email via {}:{} failed: {e}.{hint}", cfg.host, cfg.port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    fn cfg(params: serde_json::Value) -> Result<Config> {
        let secrets: HashMap<String, String> = [("password".to_string(), "pw".to_string())].into_iter().collect();
        Config::from(&Params::new(&params, &secrets))
    }

    #[test]
    fn parses_config_with_defaults() {
        let c = cfg(json!({"host": "smtp.x.org", "username": "me@x.org", "to": ["a@x.org", "b@x.org"]})).unwrap();
        assert_eq!(c.port, 587);
        assert_eq!(c.security, Security::StartTls);
        assert_eq!(c.from.email.to_string(), "me@x.org");
        assert_eq!(c.to.len(), 2);
        let c = cfg(json!({"host": "h", "security": "tls", "from": "Scout <s@x.org>", "to": "a@x.org"})).unwrap();
        assert_eq!(c.port, 465);
        assert!(c.credentials.is_none());
    }

    #[test]
    fn rejects_bad_config() {
        assert!(cfg(json!({"host": "h", "from": "s@x.org", "to": []})).is_err());
        assert!(cfg(json!({"host": "h", "from": "not an address", "to": ["a@x.org"]})).is_err());
        assert!(cfg(json!({"host": "https://h", "from": "s@x.org", "to": ["a@x.org"]})).is_err());
        assert!(cfg(json!({"host": "h", "from": "s@x.org", "to": ["a@x.org"], "port": 70000})).is_err());
    }

    #[test]
    fn builds_multipart_email() {
        let c = cfg(json!({"host": "h", "from": "s@x.org", "to": ["a@x.org"]})).unwrap();
        let msg = Message {
            title: "Scout · T: 1 new".into(),
            text: "Plain body".into(),
            html: "<b>A &amp; B</b>\nline".into(),
            ..Default::default()
        };
        let html = html_body(&msg);
        assert!(html.contains("<b>A &amp; B</b><br>\nline"));
        let raw = String::from_utf8_lossy(&build_email(&c, &msg).unwrap().formatted()).to_string();
        assert!(raw.contains("multipart/alternative"));
        assert!(raw.contains("text/plain"));
        assert!(raw.contains("text/html"));
        assert!(raw.contains("To: a@x.org"));
    }
}
