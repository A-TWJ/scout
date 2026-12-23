//! Notification dispatch: picks qualifying items, routes them to channels by mode,
//! and honors quiet hours, the hourly limit (per channel) and "never notify twice".
//! Digests can open with a short briefing written by the deep model; when that fails or
//! takes too long, the digest goes out without it.

use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Timelike};

use super::app::{now, Core, REPO_URL};
use super::db::notifyq::{self, REASON_DEFERRED, REASON_DIGEST};
use super::db::{briefings, config, items, topics};
use super::providers;
use super::secrets::{channel_key, channel_prefix};
use crate::ai;
use crate::models::{
    Analysis, Channel, Item, ItemId, NotifyMode, NotifyRules, QuietHours, Topic, TopicBriefing, TopicId, Triage,
};
use crate::notify::{self, Message, NotifyCtx};

const SEND_TIMEOUT: Duration = Duration::from_secs(60);
/// Longest a message waits for its briefing, including the wait for a free AI slot.
const BRIEFING_TIMEOUT: Duration = Duration::from_secs(120);
/// Fewest items for a briefing: daily and weekly digests, and per-scan messages.
const BRIEFING_MIN_DIGEST: usize = 2;
const BRIEFING_MIN_PER_SCAN: usize = 5;

// ------------------------------------------------------------------ pure rules

/// "HH:MM" -> minutes after midnight.
pub fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Is `minute` (of the local day) inside the quiet window? Handles windows across midnight.
pub fn in_quiet_hours(q: &QuietHours, minute: u32) -> bool {
    if !q.enabled {
        return false;
    }
    let (Some(start), Some(end)) = (parse_hhmm(&q.start), parse_hhmm(&q.end)) else {
        return false;
    };
    match start.cmp(&end) {
        std::cmp::Ordering::Equal => false,
        std::cmp::Ordering::Less => minute >= start && minute < end,
        std::cmp::Ordering::Greater => minute >= start || minute < end,
    }
}

pub fn quiet_now(q: &QuietHours) -> bool {
    let t = Local::now();
    in_quiet_hours(q, t.hour() * 60 + t.minute())
}

/// `max` = 0 means unlimited.
pub fn rate_allows(sent_last_hour: u32, max: u32) -> bool {
    max == 0 || sent_last_hour < max
}

fn at_hour<Tz: TimeZone>(tz: &Tz, date: NaiveDate, hour: u32) -> Option<DateTime<Tz>> {
    let naive = date.and_hms_opt(hour, 0, 0)?;
    // In a DST gap the hour does not exist; use the next one.
    tz.from_local_datetime(&naive)
        .earliest()
        .or_else(|| tz.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest())
}

/// Unix time of the most recent digest slot at or before `now`.
pub fn digest_slot<Tz: TimeZone>(now: &DateTime<Tz>, weekly: bool, hour: u8, weekday: u8) -> Option<i64> {
    let tz = now.timezone();
    let hour = hour.min(23) as u32;
    let today = now.date_naive();
    let step = if weekly { 7 } else { 1 };
    let mut date = if weekly {
        let back = (now.weekday().num_days_from_monday() + 7 - weekday.min(6) as u32) % 7;
        today - chrono::Duration::days(back as i64)
    } else {
        today
    };
    let mut slot = at_hour(&tz, date, hour)?;
    if slot > *now {
        date -= chrono::Duration::days(step);
        slot = at_hour(&tz, date, hour)?;
    }
    Some(slot.timestamp())
}

/// Does a message of `count` items for a topic with these rules open with a briefing?
pub fn wants_briefing(rules: &NotifyRules, count: usize) -> bool {
    rules.briefing
        && match rules.mode {
            NotifyMode::Daily | NotifyMode::Weekly => count >= BRIEFING_MIN_DIGEST,
            NotifyMode::PerScan => count >= BRIEFING_MIN_PER_SCAN,
            NotifyMode::Instant => false,
        }
}

/// Runs `fut`, giving up after `limit`.
async fn within<T>(limit: Duration, fut: impl Future<Output = Result<T>>) -> Result<T> {
    match tokio::time::timeout(limit, fut).await {
        Ok(r) => r,
        Err(_) => Err(anyhow!("timed out after {} s", limit.as_secs())),
    }
}

/// The message for `items`, opened with `briefing` when there is one.
fn digest_message(core: &Core, topic: &Topic, items: &[Item], briefing: Option<&str>) -> Message {
    let mut msg = notify::build_message(&core.settings().template, &topic.name, items);
    if let Some(b) = briefing {
        notify::add_briefing(&mut msg, b);
    }
    msg
}

// ------------------------------------------------------------------ briefing

/// Briefings written during one dispatch pass, by item set, so channels that receive the same
/// items share one call. Failures are remembered too, so they are not retried per channel.
#[derive(Default)]
struct Briefings(HashMap<Vec<ItemId>, Option<String>>);

impl Briefings {
    async fn get(&mut self, core: &Arc<Core>, topic: &Topic, items: &[Item]) -> Option<String> {
        if !wants_briefing(&topic.notify, items.len()) {
            return None;
        }
        let mut key: Vec<ItemId> = items.iter().map(|i| i.id).collect();
        key.sort_unstable();
        if let Some(b) = self.0.get(&key) {
            return b.clone();
        }
        let b = write_briefing(core, topic, items).await;
        self.0.insert(key, b.clone());
        b
    }
}

/// Writes the briefing with the active provider's deep model, records its cost and keeps it
/// as the topic's latest. None (with a warning) when it fails or takes too long.
async fn write_briefing(core: &Arc<Core>, topic: &Topic, items: &[Item]) -> Option<String> {
    let work = async {
        providers::scans_may_spend(core).await?;
        let client = providers::active_client(core).await?;
        let _permit = core.ai_limit.acquire().await;
        let (text, usage) = ai::briefing(&client, topic, items).await?;
        providers::record_usage(core, Some(topic.id), &client.config, "briefing", &usage).await;
        Ok(text)
    };
    let text = match within(BRIEFING_TIMEOUT, work).await {
        Ok(t) => t,
        Err(e) => {
            core.warn(Some(topic.id), format!("Sending the digest without a briefing: {e:#}"));
            return None;
        }
    };
    let latest =
        TopicBriefing { topic_id: topic.id, text: text.clone(), item_count: items.len() as u32, created_at: now() };
    match core.db.call(move |c| briefings::save(c, &latest)).await {
        Ok(()) => core.sink.items_changed(Some(topic.id)),
        Err(e) => core.warn(Some(topic.id), format!("cannot store the briefing: {e:#}")),
    }
    Some(text)
}

// ------------------------------------------------------------------ channels

fn notify_ctx(core: &Arc<Core>) -> NotifyCtx {
    let sink = core.sink.clone();
    NotifyCtx { http: core.http.clone(), desktop: Some(Arc::new(move |t: &str, b: &str| sink.desktop_notify(t, b))) }
}

/// Secret field values of a channel, from the keychain.
async fn channel_secrets(core: &Arc<Core>, ch: &Channel) -> Result<HashMap<String, String>> {
    let core2 = core.clone();
    let (id, kind) = (ch.id.clone(), ch.kind.clone());
    tokio::task::spawn_blocking(move || {
        let mut fields: Vec<String> = notify::registry()
            .into_iter()
            .filter(|i| i.kind == kind)
            .flat_map(|i| i.fields.into_iter().filter(|f| f.secret).map(|f| f.key))
            .collect();
        let prefix = channel_prefix(&id);
        for key in core2.secrets.keys_with_prefix(&prefix)? {
            let field = key[prefix.len()..].to_string();
            if !fields.contains(&field) {
                fields.push(field);
            }
        }
        let mut out = HashMap::new();
        for f in fields {
            if let Some(v) = core2.secrets.get(&channel_key(&id, &f))? {
                out.insert(f, v);
            }
        }
        Ok(out)
    })
    .await?
}

async fn send_message(core: &Arc<Core>, ch: &Channel, msg: &Message) -> Result<()> {
    let secrets = channel_secrets(core, ch).await?;
    let ctx = notify_ctx(core);
    match tokio::time::timeout(SEND_TIMEOUT, notify::send(&ch.kind, &ctx, &ch.params, &secrets, msg)).await {
        Ok(r) => r,
        Err(_) => Err(anyhow!("timed out after {} s", SEND_TIMEOUT.as_secs())),
    }
}

/// Sends `items` as one message on `ch` and records it. Errors are logged.
async fn deliver(core: &Arc<Core>, topic: &Topic, ch: &Channel, items: &[Item], briefing: Option<&str>) -> bool {
    if items.is_empty() {
        return true;
    }
    let msg = digest_message(core, topic, items, briefing);
    match send_message(core, ch, &msg).await {
        Ok(()) => {
            let ids: Vec<ItemId> = items.iter().map(|i| i.id).collect();
            let ch_id = ch.id.clone();
            if let Err(e) = core.db.call(move |c| notifyq::mark_sent(c, &ch_id, &ids, now())).await {
                core.warn(Some(topic.id), format!("cannot record a sent notification: {e:#}"));
            }
            let what = if items.len() == 1 { "1 item".to_string() } else { format!("{} items", items.len()) };
            core.info(Some(topic.id), format!("Notified {what} via {}.", ch.name));
            true
        }
        Err(e) => {
            core.error(Some(topic.id), format!("Notification via {} failed: {e:#}", ch.name));
            false
        }
    }
}

async fn sent_last_hour(core: &Arc<Core>, ch: &str) -> u32 {
    let ch = ch.to_string();
    core.db.call(move |c| notifyq::sent_last_hour(c, &ch, now())).await.unwrap_or(0)
}

async fn load_channel(core: &Arc<Core>, id: &str) -> Option<Channel> {
    let id = id.to_string();
    core.db.call(move |c| config::get_channel(c, &id)).await.ok().flatten()
}

// ------------------------------------------------------------------ routing

/// After a scan: instant / per-scan send now, daily / weekly are queued for the digest.
pub async fn after_scan(core: &Arc<Core>, topic: &Topic, ids: &[ItemId]) {
    route(core, topic, ids).await
}

/// After manual AI jobs: only `instant` topics notify immediately.
pub async fn on_scored(core: &Arc<Core>, topic_id: TopicId, ids: &[ItemId]) {
    let Ok(Some(topic)) = core.db.call(move |c| topics::get(c, topic_id)).await else {
        return;
    };
    if topic.notify.mode == NotifyMode::Instant {
        route(core, &topic, ids).await
    }
}

async fn route(core: &Arc<Core>, topic: &Topic, ids: &[ItemId]) {
    let rules = topic.notify.clone();
    if !rules.enabled || rules.channel_ids.is_empty() || ids.is_empty() {
        return;
    }
    let ids_owned = ids.to_vec();
    let items: Vec<Item> = match core.db.call(move |c| items::get_many(c, &ids_owned)).await {
        Ok(v) => v.into_iter().filter(|it| notify::qualifies(&rules, it)).collect(),
        Err(e) => {
            core.error(Some(topic.id), format!("cannot load items to notify: {e:#}"));
            return;
        }
    };
    if items.is_empty() {
        return;
    }
    let settings = core.settings();
    let mut briefings = Briefings::default();
    for ch_id in &rules.channel_ids {
        let Some(ch) = load_channel(core, ch_id).await else { continue };
        if !ch.enabled {
            continue;
        }
        let candidate: Vec<ItemId> = items.iter().map(|i| i.id).collect();
        let ch_id2 = ch.id.clone();
        let fresh = core.db.call(move |c| notifyq::fresh_for_channel(c, &ch_id2, &candidate)).await.unwrap_or_default();
        let fresh_items: Vec<Item> = items.iter().filter(|i| fresh.contains(&i.id)).cloned().collect();
        if fresh_items.is_empty() {
            continue;
        }
        match rules.mode {
            NotifyMode::Daily | NotifyMode::Weekly => {
                enqueue(core, topic.id, &ch.id, &fresh, REASON_DIGEST).await;
            }
            NotifyMode::Instant | NotifyMode::PerScan => {
                if quiet_now(&settings.quiet_hours) {
                    enqueue(core, topic.id, &ch.id, &fresh, REASON_DEFERRED).await;
                    core.info(
                        Some(topic.id),
                        format!("Quiet hours: {} notification(s) for {} held back.", fresh.len(), ch.name),
                    );
                    continue;
                }
                let groups: Vec<Vec<Item>> = if rules.mode == NotifyMode::Instant {
                    fresh_items.into_iter().map(|i| vec![i]).collect()
                } else {
                    vec![fresh_items]
                };
                let mut held: Vec<ItemId> = vec![];
                for group in groups {
                    if !held.is_empty()
                        || !rate_allows(sent_last_hour(core, &ch.id).await, settings.max_notifications_per_hour)
                    {
                        held.extend(group.iter().map(|i| i.id));
                        continue;
                    }
                    let briefing = briefings.get(core, topic, &group).await;
                    deliver(core, topic, &ch, &group, briefing.as_deref()).await;
                }
                if !held.is_empty() {
                    enqueue(core, topic.id, &ch.id, &held, REASON_DEFERRED).await;
                    core.warn(
                        Some(topic.id),
                        format!(
                            "Hourly notification limit reached on {}; {} item(s) will follow.",
                            ch.name,
                            held.len()
                        ),
                    );
                }
            }
        }
    }
}

async fn enqueue(core: &Arc<Core>, topic: TopicId, ch: &str, ids: &[ItemId], reason: &'static str) {
    let (ch, ids) = (ch.to_string(), ids.to_vec());
    if let Err(e) = core.db.call(move |c| notifyq::enqueue(c, topic, &ch, &ids, reason, now())).await {
        core.error(Some(topic), format!("cannot queue notifications: {e:#}"));
    }
}

// ------------------------------------------------------------------ periodic flush

fn digest_meta_key(topic: TopicId) -> String {
    format!("digest_sent:{topic}")
}

/// Sends held-back notifications and due digests. Called by the scheduler every minute.
pub async fn flush_due(core: &Arc<Core>) {
    let settings = core.settings();
    if quiet_now(&settings.quiet_hours) {
        return;
    }
    let all_topics: HashMap<TopicId, Topic> = match core.db.call(|c| topics::list(c)).await {
        Ok(v) => v.into_iter().map(|t| (t.id, t)).collect(),
        Err(e) => {
            core.error(None, format!("cannot load topics: {e:#}"));
            return;
        }
    };

    // Topics whose digest slot has come.
    let local_now = Local::now();
    let mut digest_due: Vec<(TopicId, i64)> = vec![];
    for t in all_topics.values() {
        let weekly = match t.notify.mode {
            NotifyMode::Daily => false,
            NotifyMode::Weekly => true,
            _ => continue,
        };
        let Some(slot) = digest_slot(&local_now, weekly, t.notify.digest_hour, t.notify.digest_weekday) else {
            continue;
        };
        let key = digest_meta_key(t.id);
        let last: i64 = core
            .db
            .call(move |c| config::get_meta(c, &key))
            .await
            .ok()
            .flatten()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        if slot > last {
            digest_due.push((t.id, slot));
        }
    }

    let mut batches = vec![];
    if let Ok(p) = core.db.call(|c| notifyq::pending(c, REASON_DEFERRED, None)).await {
        batches.extend(p);
    }
    if let Ok(p) = core.db.call(|c| notifyq::pending(c, REASON_DIGEST, None)).await {
        for ((topic_id, ch), ids) in p {
            let still_digest = all_topics
                .get(&topic_id)
                .map(|t| matches!(t.notify.mode, NotifyMode::Daily | NotifyMode::Weekly))
                .unwrap_or(false);
            // Digest items go out at their slot; if the topic left digest mode, send them now.
            if !still_digest || digest_due.iter().any(|(t, _)| *t == topic_id) {
                batches.push(((topic_id, ch), ids));
            }
        }
    }

    let mut briefings = Briefings::default();
    // Topics with something left for the app to show: their digest slot stays open.
    let mut waiting: Vec<TopicId> = vec![];
    for ((topic_id, ch_id), ids) in batches {
        let (Some(topic), Some(ch)) = (all_topics.get(&topic_id), load_channel(core, &ch_id).await) else {
            let ch2 = ch_id.clone();
            let _ = core.db.call(move |c| notifyq::dequeue(c, &ch2, &ids)).await;
            continue;
        };
        if !ch.enabled {
            continue;
        }
        // The command line has no desktop to notify on: what is queued for it waits for the app.
        if ch.kind == notify::DESKTOP_KIND && !core.sink.shows_desktop_notifications() {
            waiting.push(topic_id);
            continue;
        }
        if !rate_allows(sent_last_hour(core, &ch.id).await, settings.max_notifications_per_hour) {
            continue;
        }
        let ids2 = ids.clone();
        let Ok(list) = core.db.call(move |c| items::get_many(c, &ids2)).await else { continue };
        if list.is_empty() {
            let ch2 = ch.id.clone();
            let _ = core.db.call(move |c| notifyq::dequeue(c, &ch2, &ids)).await;
            continue;
        }
        let briefing = briefings.get(core, topic, &list).await;
        deliver(core, topic, &ch, &list, briefing.as_deref()).await;
    }

    for (topic_id, slot) in digest_due.into_iter().filter(|(t, _)| !waiting.contains(t)) {
        let key = digest_meta_key(topic_id);
        let _ = core.db.call(move |c| config::set_meta(c, &key, &slot.to_string())).await;
    }
}

// ------------------------------------------------------------------ test

pub async fn test_channel(core: &Arc<Core>, id: &str) -> Result<()> {
    let ch = load_channel(core, id).await.ok_or_else(|| anyhow!("Channel not found."))?;
    let sample = Item {
        id: 0,
        title: "Scout test notification".into(),
        source_kind: "scout".into(),
        source_label: "Scout".into(),
        url: REPO_URL.into(),
        triage: Some(Triage {
            value: 87,
            risk: 12,
            relevance: 90,
            one_liner: "If you can read this, the channel works.".into(),
            ..Default::default()
        }),
        analysis: Some(Analysis {
            value: 87,
            risk: 12,
            relevance: 90,
            read_priority: "must-read".into(),
            tldr: "If you can read this, the channel works.".into(),
            ..Default::default()
        }),
        value: Some(87),
        risk: Some(12),
        relevance: Some(90),
        priority: Some("must-read".into()),
        ..Default::default()
    };
    let msg = notify::build_message(&core.settings().template, "Test", &[sample]);
    send_message(core, &ch, &msg).await?;
    core.info(None, format!("Test notification sent via {}.", ch.name));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, Utc};

    fn q(start: &str, end: &str) -> QuietHours {
        QuietHours { enabled: true, start: start.into(), end: end.into() }
    }

    #[test]
    fn quiet_hours_across_midnight() {
        let qh = q("22:00", "07:00");
        assert!(in_quiet_hours(&qh, 23 * 60 + 30));
        assert!(in_quiet_hours(&qh, 22 * 60));
        assert!(in_quiet_hours(&qh, 6 * 60 + 59));
        assert!(!in_quiet_hours(&qh, 7 * 60));
        assert!(!in_quiet_hours(&qh, 12 * 60));
    }

    #[test]
    fn quiet_hours_same_day_and_disabled() {
        let qh = q("12:00", "13:30");
        assert!(in_quiet_hours(&qh, 12 * 60 + 45));
        assert!(!in_quiet_hours(&qh, 13 * 60 + 30));
        assert!(!in_quiet_hours(&QuietHours { enabled: false, ..qh.clone() }, 12 * 60 + 45));
        assert!(!in_quiet_hours(&q("bad", "07:00"), 3 * 60));
        assert!(!in_quiet_hours(&q("08:00", "08:00"), 8 * 60));
    }

    #[test]
    fn rate_limit() {
        assert!(rate_allows(19, 20));
        assert!(!rate_allows(20, 20));
        assert!(rate_allows(500, 0));
    }

    #[test]
    fn digest_slots() {
        let tz = FixedOffset::east_opt(3600).unwrap();
        // Thursday 2026-12-10 09:30 local
        let now = tz.with_ymd_and_hms(2026, 12, 10, 9, 30, 0).unwrap();
        let daily = digest_slot(&now, false, 8, 0).unwrap();
        assert_eq!(daily, tz.with_ymd_and_hms(2026, 12, 10, 8, 0, 0).unwrap().timestamp());
        let daily_later = digest_slot(&now, false, 18, 0).unwrap();
        assert_eq!(daily_later, tz.with_ymd_and_hms(2026, 12, 9, 18, 0, 0).unwrap().timestamp());
        // Weekly on Monday 08:00 -> Monday 2026-12-07
        let weekly = digest_slot(&now, true, 8, 0).unwrap();
        assert_eq!(weekly, tz.with_ymd_and_hms(2026, 12, 7, 8, 0, 0).unwrap().timestamp());
        // Weekly on Thursday 10:00 has not happened yet today -> previous Thursday
        let weekly2 = digest_slot(&now, true, 10, 3).unwrap();
        assert_eq!(weekly2, tz.with_ymd_and_hms(2026, 12, 3, 10, 0, 0).unwrap().timestamp());
        assert!(digest_slot(&Utc::now(), false, 99, 0).is_some());
    }

    #[test]
    fn never_twice_on_a_channel() {
        use crate::core::db::{items as dbi, topics as dbt, Db};
        use crate::models::NewItem;
        let db = Db::open_in_memory().unwrap();
        let t = db.with(|c| dbt::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)).unwrap();
        let ids = db
            .with(|c| {
                dbi::insert_new(
                    c,
                    t.id,
                    &[
                        NewItem {
                            external_id: "a".into(),
                            title: "First interesting title".into(),
                            ..Default::default()
                        },
                        NewItem {
                            external_id: "b".into(),
                            title: "Second interesting title".into(),
                            ..Default::default()
                        },
                    ],
                    1,
                )
            })
            .unwrap()
            .new;
        db.with(|c| notifyq::mark_sent(c, "ch1", &ids[..1], 100)).unwrap();
        db.with(|c| notifyq::enqueue(c, t.id, "ch1", &ids[1..], REASON_DIGEST, 100)).unwrap();
        assert!(db.with(|c| notifyq::fresh_for_channel(c, "ch1", &ids)).unwrap().is_empty());
        assert_eq!(db.with(|c| notifyq::fresh_for_channel(c, "ch2", &ids)).unwrap().len(), 2);
        assert_eq!(db.with(|c| notifyq::sent_last_hour(c, "ch1", 200)).unwrap(), 1);
        assert_eq!(db.with(|c| notifyq::sent_last_hour(c, "ch1", 100 + 3601)).unwrap(), 0);
        let pending = db.with(|c| notifyq::pending(c, REASON_DIGEST, Some(t.id))).unwrap();
        assert_eq!(pending.values().next().unwrap(), &ids[1..].to_vec());
    }

    #[test]
    fn briefing_by_mode_and_size() {
        let rules = |mode, briefing| NotifyRules { mode, briefing, ..Default::default() };
        assert!(!wants_briefing(&rules(NotifyMode::Daily, false), 10));
        assert!(wants_briefing(&rules(NotifyMode::Daily, true), 2));
        assert!(!wants_briefing(&rules(NotifyMode::Daily, true), 1));
        assert!(wants_briefing(&rules(NotifyMode::Weekly, true), 2));
        assert!(!wants_briefing(&rules(NotifyMode::PerScan, true), 4));
        assert!(wants_briefing(&rules(NotifyMode::PerScan, true), 5));
        assert!(!wants_briefing(&rules(NotifyMode::Instant, true), 1));
        assert!(!NotifyRules::default().briefing);
    }

    #[tokio::test]
    async fn slow_work_is_abandoned() {
        let r: Result<()> = within(Duration::from_millis(20), std::future::pending()).await;
        assert_eq!(r.unwrap_err().to_string(), "timed out after 0 s");
        assert_eq!(within(Duration::from_secs(5), async { Ok(7) }).await.unwrap(), 7);
    }
}
