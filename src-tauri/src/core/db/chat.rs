//! The conversation about each item ("Ask about this"): questions and answers, oldest first.

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::{ChatMessage, ItemId};

/// Messages kept per item. Older exchanges are dropped as new ones are added.
pub const MAX_STORED_MESSAGES: usize = 60;

pub fn list(c: &Connection, item_id: ItemId) -> Result<Vec<ChatMessage>> {
    let mut st = c.prepare(
        "SELECT id, item_id, role, content, based_on, created_at FROM item_chat WHERE item_id = ?1 ORDER BY id",
    )?;
    let rows = st
        .query_map([item_id], |r| {
            Ok(ChatMessage {
                id: r.get(0)?,
                item_id: r.get(1)?,
                role: r.get(2)?,
                content: r.get(3)?,
                based_on: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Stores a question and its answer together, then trims the item's history to `keep` messages.
pub fn add_exchange(
    c: &mut Connection,
    item_id: ItemId,
    question: &str,
    answer: &str,
    based_on: &str,
    now: i64,
    keep: usize,
) -> Result<()> {
    let tx = c.transaction()?;
    let insert = "INSERT INTO item_chat (item_id, role, content, based_on, created_at) VALUES (?1, ?2, ?3, ?4, ?5)";
    tx.execute(insert, params![item_id, "user", question, None::<String>, now])?;
    tx.execute(insert, params![item_id, "assistant", answer, based_on, now])?;
    // Keep an even count so the history still starts with a question.
    let keep = (keep.max(2) / 2 * 2) as i64;
    tx.execute(
        "DELETE FROM item_chat WHERE item_id = ?1 AND id NOT IN
         (SELECT id FROM item_chat WHERE item_id = ?1 ORDER BY id DESC LIMIT ?2)",
        params![item_id, keep],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn clear(c: &Connection, item_id: ItemId) -> Result<()> {
    c.execute("DELETE FROM item_chat WHERE item_id = ?1", [item_id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{items, topics, Db};
    use crate::models::{NewItem, Topic};

    fn setup() -> (Db, ItemId) {
        let db = Db::open_in_memory().unwrap();
        let id = db
            .with(|c| {
                let t = topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)?;
                let item = NewItem {
                    external_id: "arxiv:1".into(),
                    title: "A study of branch predictors".into(),
                    ..Default::default()
                };
                Ok(items::insert_new(c, t.id, &[item], 1)?.new[0])
            })
            .unwrap();
        (db, id)
    }

    #[test]
    fn round_trip_and_clear() {
        let (db, id) = setup();
        db.with(|c| add_exchange(c, id, "Is the dataset public?", "Yes, on **Zenodo**.", "extracted-text", 5, 10))
            .unwrap();
        let msgs = db.with(|c| list(c, id)).unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!((msgs[0].role.as_str(), msgs[0].content.as_str()), ("user", "Is the dataset public?"));
        assert_eq!(msgs[0].based_on, None);
        assert_eq!(msgs[1].role, "assistant");
        assert_eq!(msgs[1].based_on.as_deref(), Some("extracted-text"));
        assert_eq!((msgs[1].item_id, msgs[1].created_at), (id, 5));
        db.with(|c| clear(c, id)).unwrap();
        assert!(db.with(|c| list(c, id)).unwrap().is_empty());
    }

    #[test]
    fn history_is_capped_to_whole_exchanges() {
        let (db, id) = setup();
        for i in 0..6 {
            db.with(|c| add_exchange(c, id, &format!("q{i}"), &format!("a{i}"), "abstract", i, 5)).unwrap();
        }
        let msgs = db.with(|c| list(c, id)).unwrap();
        let contents: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
        assert_eq!(contents, ["q4", "a4", "q5", "a5"]);
    }

    #[test]
    fn deleting_the_item_deletes_its_conversation() {
        let (db, id) = setup();
        db.with(|c| add_exchange(c, id, "q", "a", "abstract", 1, 10)).unwrap();
        db.with(|c| items::delete(c, &[id])).unwrap();
        let left: i64 = db.with(|c| Ok(c.query_row("SELECT COUNT(*) FROM item_chat", [], |r| r.get(0))?)).unwrap();
        assert_eq!(left, 0);
    }
}
