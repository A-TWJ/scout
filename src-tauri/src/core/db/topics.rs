//! Topics are stored as JSON; id, created_at and last_scan live in columns.

use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{Topic, TopicId, TopicStats};

fn from_row(r: &Row) -> rusqlite::Result<(TopicId, String, i64, Option<i64>)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
}

fn decode((id, json, created_at, last_scan): (TopicId, String, i64, Option<i64>)) -> Topic {
    // A topic saved by an older build may lack fields; serde defaults fill them in.
    let mut t: Topic = serde_json::from_str(&json).unwrap_or_default();
    t.id = id;
    t.created_at = created_at;
    t.last_scan = last_scan;
    t.normalize();
    if t.name.is_empty() {
        t.name = format!("Topic {id}");
    }
    t
}

/// Every topic row, "My papers" included.
pub fn list_all(c: &Connection) -> Result<Vec<Topic>> {
    let mut st = c.prepare("SELECT id, json, created_at, last_scan FROM topics ORDER BY id")?;
    let rows = st.query_map([], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(decode).collect())
}

/// The topics the user follows. "My papers" is not one of them: it is never scanned,
/// edited or deleted (see [`library`]).
pub fn list(c: &Connection) -> Result<Vec<Topic>> {
    Ok(list_all(c)?.into_iter().filter(|t| !t.is_library()).collect())
}

/// "My papers", created the first time it is asked for.
pub fn library(c: &Connection, now: i64) -> Result<Topic> {
    match list_all(c)?.into_iter().find(Topic::is_library) {
        Some(t) => Ok(t),
        None => insert(c, &Topic::library(), now),
    }
}

pub fn get(c: &Connection, id: TopicId) -> Result<Option<Topic>> {
    let row =
        c.query_row("SELECT id, json, created_at, last_scan FROM topics WHERE id = ?1", [id], from_row).optional()?;
    Ok(row.map(decode))
}

pub fn require(c: &Connection, id: TopicId) -> Result<Topic> {
    get(c, id)?.ok_or_else(|| anyhow!("topic {id} not found"))
}

pub fn insert(c: &Connection, topic: &Topic, now: i64) -> Result<Topic> {
    let mut topic = topic.clone();
    topic.normalize();
    let topic = &topic;
    let created = if topic.created_at > 0 { topic.created_at } else { now };
    c.execute(
        "INSERT INTO topics (json, created_at, last_scan) VALUES (?1, ?2, NULL)",
        params![serde_json::to_string(topic)?, created],
    )?;
    require(c, c.last_insert_rowid())
}

/// Updates the editable fields; created_at and last_scan are kept from the database.
pub fn update(c: &Connection, topic: &Topic) -> Result<Topic> {
    let mut topic = topic.clone();
    topic.normalize();
    let topic = &topic;
    let n = c.execute("UPDATE topics SET json = ?1 WHERE id = ?2", params![serde_json::to_string(topic)?, topic.id])?;
    if n == 0 {
        return Err(anyhow!("topic {} not found", topic.id));
    }
    require(c, topic.id)
}

pub fn delete(c: &Connection, id: TopicId) -> Result<()> {
    c.execute("DELETE FROM notify_queue WHERE topic_id = ?1", [id])?;
    c.execute("DELETE FROM topics WHERE id = ?1", [id])?;
    Ok(())
}

pub fn set_last_scan(c: &Connection, id: TopicId, ts: i64) -> Result<()> {
    c.execute("UPDATE topics SET last_scan = ?1 WHERE id = ?2", params![ts, id])?;
    Ok(())
}

pub fn stats(c: &Connection) -> Result<Vec<TopicStats>> {
    let mut st = c.prepare(
        "SELECT t.id,
                COUNT(i.id) FILTER (WHERE i.status != 'archived'),
                COUNT(i.id) FILTER (WHERE i.status = 'new'),
                COUNT(i.id) FILTER (WHERE i.starred = 1),
                COUNT(i.id) FILTER (WHERE i.priority = 'must-read' AND i.status != 'archived'),
                COUNT(i.id) FILTER (WHERE i.feedback = 'up'),
                COUNT(i.id) FILTER (WHERE i.feedback = 'down'),
                COUNT(i.id) FILTER (WHERE i.error IS NOT NULL AND i.error_kind < 2 AND i.status != 'archived'),
                COUNT(i.id) FILTER (WHERE i.error IS NULL AND i.triage_json IS NULL AND i.analysis_json IS NULL
                                      AND i.status != 'archived'
                                      AND i.fetched_at >= CAST(strftime('%s', 'now') AS INTEGER) - ?1 * 86400
                                      AND COALESCE(json_extract(t.json, '$.automation.autoTriage'), 1) != 0)
         FROM topics t LEFT JOIN items i ON i.topic_id = t.id AND i.duplicate_of IS NULL
         GROUP BY t.id ORDER BY t.id",
    )?;
    // The most common error of each topic's failed items, to say what went wrong.
    let mut errors: std::collections::HashMap<TopicId, String> = std::collections::HashMap::new();
    {
        let mut st = c.prepare(
            "SELECT topic_id, error FROM items
             WHERE error IS NOT NULL AND error_kind < 2 AND status != 'archived' AND duplicate_of IS NULL
             GROUP BY topic_id, error ORDER BY COUNT(*) DESC, MAX(id) DESC",
        )?;
        let found = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        for (topic, error) in found {
            errors.entry(topic).or_insert(error);
        }
    }
    let rows = st
        .query_map([super::items::UNSCORED_DAYS], |r| {
            Ok(TopicStats {
                topic_id: r.get(0)?,
                total: r.get(1)?,
                unread: r.get(2)?,
                starred: r.get(3)?,
                must_read: r.get(4)?,
                liked: r.get(5)?,
                disliked: r.get(6)?,
                failed: r.get(7)?,
                unscored: r.get(8)?,
                failed_error: None,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(|s| TopicStats { failed_error: errors.remove(&s.topic_id), ..s }).collect())
}
