//! Notification bookkeeping: pending queue (digests, quiet hours, rate limit),
//! sent log (rate limit) and per-channel "already notified" marks.

use std::collections::BTreeMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::{ItemId, TopicId};

/// Waits for the topic's daily/weekly digest slot.
pub const REASON_DIGEST: &str = "digest";
/// Held back by quiet hours or the hourly limit; sent as soon as allowed.
pub const REASON_DEFERRED: &str = "deferred";

pub fn enqueue(c: &Connection, topic: TopicId, channel: &str, items: &[ItemId], reason: &str, now: i64) -> Result<()> {
    let mut st = c.prepare(
        "INSERT OR IGNORE INTO notify_queue (topic_id, channel_id, item_id, reason, queued_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for id in items {
        st.execute(params![topic, channel, id, reason, now])?;
    }
    Ok(())
}

/// Pending items grouped by (topic, channel), oldest first.
pub fn pending(
    c: &Connection,
    reason: &str,
    topic: Option<TopicId>,
) -> Result<BTreeMap<(TopicId, String), Vec<ItemId>>> {
    let mut st = c.prepare(
        "SELECT topic_id, channel_id, item_id FROM notify_queue
         WHERE reason = ?1 AND (?2 IS NULL OR topic_id = ?2) ORDER BY id",
    )?;
    let mut out: BTreeMap<(TopicId, String), Vec<ItemId>> = BTreeMap::new();
    let rows = st.query_map(params![reason, topic], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    for row in rows {
        let (t, ch, id): (TopicId, String, ItemId) = row?;
        out.entry((t, ch)).or_default().push(id);
    }
    Ok(out)
}

pub fn dequeue(c: &Connection, channel: &str, items: &[ItemId]) -> Result<()> {
    let mut st = c.prepare("DELETE FROM notify_queue WHERE channel_id = ?1 AND item_id = ?2")?;
    for id in items {
        st.execute(params![channel, id])?;
    }
    Ok(())
}

/// Items of `ids` that were neither sent nor queued on this channel yet.
pub fn fresh_for_channel(c: &Connection, channel: &str, ids: &[ItemId]) -> Result<Vec<ItemId>> {
    let mut st = c.prepare(
        "SELECT (SELECT COUNT(*) FROM notified_items WHERE channel_id = ?1 AND item_id = ?2)
              + (SELECT COUNT(*) FROM notify_queue WHERE channel_id = ?1 AND item_id = ?2)",
    )?;
    let mut out = Vec::new();
    for id in ids {
        let n: i64 = st.query_row(params![channel, id], |r| r.get(0))?;
        if n == 0 {
            out.push(*id);
        }
    }
    Ok(out)
}

pub fn mark_sent(c: &mut Connection, channel: &str, items: &[ItemId], now: i64) -> Result<()> {
    let tx = c.transaction()?;
    {
        let mut st =
            tx.prepare("INSERT OR IGNORE INTO notified_items (channel_id, item_id, ts) VALUES (?1, ?2, ?3)")?;
        for id in items {
            st.execute(params![channel, id, now])?;
        }
        let mut dq = tx.prepare("DELETE FROM notify_queue WHERE channel_id = ?1 AND item_id = ?2")?;
        for id in items {
            dq.execute(params![channel, id])?;
        }
        tx.execute("INSERT INTO notify_sent (ts, channel_id) VALUES (?1, ?2)", params![now, channel])?;
        tx.execute("DELETE FROM notify_sent WHERE ts < ?1", [now - 2 * 86_400])?;
    }
    tx.commit()?;
    Ok(())
}

/// Messages sent on this channel in the hour before `now`.
pub fn sent_last_hour(c: &Connection, channel: &str, now: i64) -> Result<u32> {
    Ok(c.query_row(
        "SELECT COUNT(*) FROM notify_sent WHERE channel_id = ?1 AND ts > ?2",
        params![channel, now - 3600],
        |r| r.get(0),
    )?)
}
