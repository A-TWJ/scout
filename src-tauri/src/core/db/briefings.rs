//! The latest digest briefing of each topic, kept until the reader dismisses it.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{TopicBriefing, TopicId};

/// Replaces the topic's briefing.
pub fn save(c: &Connection, b: &TopicBriefing) -> Result<()> {
    c.execute(
        "INSERT INTO briefings (topic_id, text, item_count, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(topic_id) DO UPDATE SET text = excluded.text, item_count = excluded.item_count,
         created_at = excluded.created_at",
        params![b.topic_id, b.text, b.item_count, b.created_at],
    )?;
    Ok(())
}

pub fn get(c: &Connection, topic: TopicId) -> Result<Option<TopicBriefing>> {
    Ok(c.query_row("SELECT topic_id, text, item_count, created_at FROM briefings WHERE topic_id = ?1", [topic], |r| {
        Ok(TopicBriefing { topic_id: r.get(0)?, text: r.get(1)?, item_count: r.get(2)?, created_at: r.get(3)? })
    })
    .optional()?)
}

pub fn dismiss(c: &Connection, topic: TopicId) -> Result<()> {
    c.execute("DELETE FROM briefings WHERE topic_id = ?1", [topic])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{topics, Db};
    use crate::models::Topic;

    #[test]
    fn latest_replaces_and_dismiss_and_cascade() {
        let db = Db::open_in_memory().unwrap();
        let t = db.with(|c| topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)).unwrap();
        let b = |text: &str, at| TopicBriefing { topic_id: t.id, text: text.into(), item_count: 3, created_at: at };
        assert_eq!(db.with(|c| get(c, t.id)).unwrap(), None);
        db.with(|c| save(c, &b("first", 1))).unwrap();
        db.with(|c| save(c, &b("second", 2))).unwrap();
        assert_eq!(db.with(|c| get(c, t.id)).unwrap(), Some(b("second", 2)));
        db.with(|c| dismiss(c, t.id)).unwrap();
        assert_eq!(db.with(|c| get(c, t.id)).unwrap(), None);
        db.with(|c| save(c, &b("third", 3))).unwrap();
        db.with(|c| topics::delete(c, t.id)).unwrap();
        assert_eq!(db.with(|c| get(c, t.id)).unwrap(), None);
    }
}
