//! Notification channels and message rendering.
//!
//! Public API used by the rest of the app:
//!   registry() -> Vec<ChannelInfo>
//!   send(kind, ctx, params, secrets, msg) -> Result<()>
//!   qualifies(rules, item) -> bool
//!   build_message(template, topic_name, items) -> Message
//!   add_briefing(&mut Message, briefing)
//!
//! Layout: `render` turns items into a [`Message`], `rules` decides what qualifies, and
//! `channels/*` holds one file per service. Each channel separates payload construction
//! (pure, unit-tested) from the network call.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use serde_json::Value;

use crate::models::{ChannelInfo, Item, MessageTemplate, NotifyRules};

mod channels;
mod escape;
mod http;
mod params;
mod render;
mod rules;

pub use render::MessageItem;

/// The kind of the channel that notifies on this computer's desktop.
pub const DESKTOP_KIND: &str = "desktop";

/// Shows a native desktop notification (title, body).
pub type DesktopNotifier = dyn Fn(&str, &str) + Send + Sync;

pub struct NotifyCtx {
    pub http: reqwest::Client,
    /// None in CLI mode.
    pub desktop: Option<Arc<DesktopNotifier>>,
}

/// A rendered notification. Channels pick the format they support.
///
/// The bodies (`text`, `markdown`, `html`) do not repeat `title`; each channel places the
/// title itself. `html` only uses the tags Telegram accepts (`b`, `i`, `a`, `code`) and keeps
/// `\n` line breaks, so channels that render full HTML convert newlines to `<br>`.
#[derive(Debug, Clone, Default)]
pub struct Message {
    pub title: String,
    pub text: String,
    pub markdown: String,
    pub html: String,
    /// Link for single-item messages.
    pub url: Option<String>,
    pub item_count: usize,
    /// Topic name the message is about (empty for test messages).
    pub topic: String,
    /// Structured per-item data for channels with rich layouts (Discord, Slack, Teams, webhooks).
    pub items: Vec<MessageItem>,
    /// Short plain-text briefing that opens a digest ("- " bullets allowed), or empty. When set,
    /// `text`, `markdown` and `html` already start with it.
    pub briefing: String,
}

/// Every channel kind with its form fields and setup instructions.
pub fn registry() -> Vec<ChannelInfo> {
    channels::registry()
}

/// Sends `msg` through the channel `kind`. Secret fields arrive in `secrets`, the rest in `params`.
pub async fn send(
    kind: &str,
    ctx: &NotifyCtx,
    params: &Value,
    secrets: &HashMap<String, String>,
    msg: &Message,
) -> Result<()> {
    channels::send(kind, ctx, params, secrets, msg).await
}

/// Does this item pass the topic's notification thresholds?
pub fn qualifies(rules: &NotifyRules, item: &Item) -> bool {
    rules::qualifies(rules, item)
}

/// Renders the items of one topic into a notification using the user's template.
pub fn build_message(template: &MessageTemplate, topic_name: &str, items: &[Item]) -> Message {
    render::build_message(template, topic_name, items)
}

/// Opens a rendered digest with a briefing, in every body format and channel.
pub fn add_briefing(msg: &mut Message, briefing: &str) {
    render::add_briefing(msg, briefing)
}

/// A sample message for the "Send test notification" button.
pub fn test_message() -> Message {
    render::test_message()
}
