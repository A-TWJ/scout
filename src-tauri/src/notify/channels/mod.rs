//! One module per notification service. Each exposes `info()` (form fields and setup help)
//! and `send()`, with payload construction kept in pure, testable functions.

use std::collections::HashMap;

use anyhow::{bail, Result};
use serde_json::Value;

use crate::models::ChannelInfo;

use super::params::Params;
use super::{Message, NotifyCtx};

mod desktop;
mod discord;
mod email;
mod gotify;
mod matrix;
mod ntfy;
mod pushover;
mod slack;
mod teams;
mod telegram;
mod webhook;

pub(crate) fn registry() -> Vec<ChannelInfo> {
    vec![
        desktop::info(),
        telegram::info(),
        discord::info(),
        slack::info(),
        teams::info(),
        email::info(),
        ntfy::info(),
        gotify::info(),
        pushover::info(),
        matrix::info(),
        webhook::info(),
    ]
}

pub(crate) async fn send(
    kind: &str,
    ctx: &NotifyCtx,
    params: &Value,
    secrets: &HashMap<String, String>,
    msg: &Message,
) -> Result<()> {
    let p = Params::new(params, secrets);
    match kind {
        desktop::KIND => desktop::send(ctx, msg),
        telegram::KIND => telegram::send(ctx, &p, msg).await,
        discord::KIND => discord::send(ctx, &p, msg).await,
        slack::KIND => slack::send(ctx, &p, msg).await,
        teams::KIND => teams::send(ctx, &p, msg).await,
        email::KIND => email::send(&p, msg).await,
        ntfy::KIND => ntfy::send(ctx, &p, msg).await,
        gotify::KIND => gotify::send(ctx, &p, msg).await,
        pushover::KIND => pushover::send(ctx, &p, msg).await,
        matrix::KIND => matrix::send(ctx, &p, msg).await,
        webhook::KIND => webhook::send(ctx, &p, msg).await,
        other => bail!("Unknown notification channel type \"{other}\""),
    }
}

/// Picks an accent color for an item: red for risky, green for high value, blue otherwise.
pub(crate) fn score_color(value: Option<u8>, risk: Option<u8>) -> u32 {
    match (value, risk) {
        (_, Some(r)) if r >= 60 => 0xEF4444,
        (Some(v), _) if v >= 80 => 0x22C55E,
        (Some(v), _) if v >= 60 => 0x6366F1,
        (Some(_), _) => 0x71717A,
        (None, _) => 0x6366F1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_is_complete_and_unique() {
        let reg = registry();
        let kinds: Vec<&str> = reg.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds.len(), 11);
        let mut dedup = kinds.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(dedup.len(), kinds.len());
        for c in &reg {
            assert!(!c.name.is_empty() && !c.description.is_empty() && !c.setup_help.is_empty(), "{}", c.kind);
            let mut keys: Vec<&str> = c.fields.iter().map(|f| f.key.as_str()).collect();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), c.fields.len(), "duplicate field key in {}", c.kind);
        }
    }

    #[test]
    fn score_colors() {
        assert_eq!(score_color(Some(90), Some(70)), 0xEF4444);
        assert_eq!(score_color(Some(90), Some(10)), 0x22C55E);
        assert_eq!(score_color(Some(65), Some(10)), 0x6366F1);
        assert_eq!(score_color(Some(30), Some(10)), 0x71717A);
    }

    #[tokio::test]
    async fn unknown_kind_errors() {
        let ctx = NotifyCtx { http: reqwest::Client::new(), desktop: None };
        let err = send("carrier-pigeon", &ctx, &Value::Null, &HashMap::new(), &Message::default()).await;
        assert!(err.is_err());
    }
}
