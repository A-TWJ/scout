//! Activity log, capped at [`MAX_ROWS`].

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::LogEntry;

pub const MAX_ROWS: i64 = 5000;

pub fn insert(c: &Connection, e: &LogEntry) -> Result<()> {
    c.execute(
        "INSERT INTO logs (ts, level, topic_id, message) VALUES (?1, ?2, ?3, ?4)",
        params![e.ts, e.level, e.topic_id, e.message],
    )?;
    Ok(())
}

pub fn trim(c: &Connection) -> Result<()> {
    c.execute("DELETE FROM logs WHERE id <= (SELECT MAX(id) FROM logs) - ?1", [MAX_ROWS])?;
    Ok(())
}

/// The newest `limit` entries, oldest first.
pub fn recent(c: &Connection, limit: u32) -> Result<Vec<LogEntry>> {
    let mut st = c.prepare(
        "SELECT ts, level, topic_id, message FROM
           (SELECT id, ts, level, topic_id, message FROM logs ORDER BY id DESC LIMIT ?1)
         ORDER BY id",
    )?;
    let rows = st
        .query_map([limit.clamp(1, MAX_ROWS as u32)], |r| {
            Ok(LogEntry { ts: r.get(0)?, level: r.get(1)?, topic_id: r.get(2)?, message: r.get(3)? })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn clear(c: &Connection) -> Result<()> {
    c.execute("DELETE FROM logs", [])?;
    Ok(())
}
