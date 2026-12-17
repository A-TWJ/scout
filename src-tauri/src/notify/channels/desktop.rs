//! Native desktop notifications through the running app.

use anyhow::{bail, Result};

use crate::models::ChannelInfo;
use crate::notify::escape::{collapse_ws, truncate};
use crate::notify::render::MIN_BRIEFING_CHARS;
use crate::notify::{Message, NotifyCtx};

pub(crate) const KIND: &str = "desktop";

const BODY_CHARS: usize = 300;
const LISTED_TITLES: usize = 5;

pub(crate) fn info() -> ChannelInfo {
    ChannelInfo {
        kind: KIND.into(),
        name: "Desktop".into(),
        description: "A native notification on this computer.".into(),
        fields: vec![],
        setup_help: "Nothing to configure. Scout shows a system notification while it is running \
(including when minimized to the tray).\n\n\
- **Windows**: make sure notifications are allowed for Scout in *Settings → System → Notifications*, and that Focus assist / Do not disturb is off.\n\
- **macOS**: allow Scout in *System Settings → Notifications*. The first notification may ask for permission.\n\
- **Linux**: a notification daemon must be running (most desktop environments include one).\n\n\
Desktop notifications are not sent from the command-line mode."
            .into(),
    }
}

/// A short body suited to a toast: the TL;DR for one item, a list of titles for a digest.
pub(crate) fn body(msg: &Message) -> String {
    let body = match msg.items.as_slice() {
        [] => msg.text.clone(),
        [only] => {
            let detail = if only.tldr.is_empty() { only.source.clone() } else { only.tldr.clone() };
            format!("{} ({})\n{detail}", only.title, only.badge())
        }
        items => {
            let mut lines: Vec<String> = items
                .iter()
                .take(LISTED_TITLES)
                .map(|i| format!("• {} ({})", truncate(&i.title, 80), i.badge()))
                .collect();
            if items.len() > LISTED_TITLES {
                lines.push(format!("and {} more", items.len() - LISTED_TITLES));
            }
            let list = lines.join("\n");
            // The briefing comes first when a useful part of it fits in what the list leaves.
            let room = BODY_CHARS.saturating_sub(list.chars().count() + 1);
            if !msg.briefing.is_empty() && room >= MIN_BRIEFING_CHARS {
                format!("{}\n{list}", truncate(&collapse_ws(&msg.briefing), room))
            } else {
                list
            }
        }
    };
    truncate(&body, BODY_CHARS)
}

pub(crate) fn send(ctx: &NotifyCtx, msg: &Message) -> Result<()> {
    let Some(show) = &ctx.desktop else {
        bail!("Desktop notifications are only available while the app is running");
    };
    show(&msg.title, &body(msg));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notify::MessageItem;

    fn item(title: &str) -> MessageItem {
        MessageItem { title: title.into(), tldr: "tl".into(), value: Some(80), risk: Some(5), ..Default::default() }
    }

    #[test]
    fn body_for_single_and_digest() {
        let one = Message { items: vec![item("A")], ..Default::default() };
        assert_eq!(body(&one), "A (V 80 · R 5)\ntl");
        let many = Message { items: (0..7).map(|i| item(&format!("T{i}"))).collect(), ..Default::default() };
        let b = body(&many);
        assert!(b.starts_with("• T0 (V 80 · R 5)\n"));
        assert!(b.ends_with("and 2 more"));
    }

    #[test]
    fn fails_without_desktop_handle() {
        let ctx = NotifyCtx { http: reqwest::Client::new(), desktop: None };
        let err = send(&ctx, &Message::default()).unwrap_err();
        assert!(err.to_string().contains("only available while the app is running"));
    }

    #[test]
    fn briefing_leads_when_room_is_left() {
        let mut few = Message { items: (0..2).map(|i| item(&format!("T{i}"))).collect(), ..Default::default() };
        crate::notify::add_briefing(&mut few, "Two themes.\n- Read T0 first, it matters most for you this week.");
        let b = body(&few);
        assert!(b.starts_with("Two themes. - Read T0 first"));
        assert!(b.ends_with("• T1 (V 80 · R 5)"));
        assert!(b.chars().count() <= BODY_CHARS);

        let long = "word ".repeat(200);
        let mut full = Message { items: (0..7).map(|_| item(&"x".repeat(80))).collect(), ..Default::default() };
        crate::notify::add_briefing(&mut full, &long);
        assert!(body(&full).starts_with("• xxx"));
    }
}
