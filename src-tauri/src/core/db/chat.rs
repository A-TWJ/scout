//! The conversation about each item ("Ask about this"): questions and answers, oldest first.

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::{AskContext, ChatMessage, DocAction, ItemId, LookupSource};

/// Messages kept per item. Older exchanges are dropped as new ones are added.
pub const MAX_STORED_MESSAGES: usize = 60;

pub fn list(c: &Connection, item_id: ItemId) -> Result<Vec<ChatMessage>> {
    let mut st = c.prepare(
        "SELECT id, item_id, role, content, based_on, created_at, context_json, sources_json, actions_json
         FROM item_chat WHERE item_id = ?1 ORDER BY id",
    )?;
    let rows = st
        .query_map([item_id], |r| {
            let json = |i: usize| r.get::<_, Option<String>>(i);
            Ok(ChatMessage {
                id: r.get(0)?,
                item_id: r.get(1)?,
                role: r.get(2)?,
                content: r.get(3)?,
                based_on: r.get(4)?,
                created_at: r.get(5)?,
                context: json(6)?.and_then(|j| serde_json::from_str(&j).ok()),
                sources: json(7)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
                actions: json(8)?.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default(),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// A question with the passage it was about, and its answer with what it was given from the
/// network and what it does on the open document.
pub struct Exchange<'a> {
    pub question: &'a str,
    pub context: Option<&'a AskContext>,
    pub answer: &'a str,
    pub based_on: &'a str,
    pub sources: &'a [LookupSource],
    pub actions: &'a [DocAction],
}

/// Stores a question and its answer together, then trims the item's history to `keep` messages.
pub fn add_exchange(c: &mut Connection, item_id: ItemId, x: &Exchange, now: i64, keep: usize) -> Result<()> {
    let tx = c.transaction()?;
    let insert = "INSERT INTO item_chat (item_id, role, content, based_on, created_at, context_json, sources_json,
                                         actions_json)
                  VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)";
    let none = None::<String>;
    let context = x.context.map(serde_json::to_string).transpose()?;
    let sources = (!x.sources.is_empty()).then(|| serde_json::to_string(x.sources)).transpose()?;
    let actions = (!x.actions.is_empty()).then(|| serde_json::to_string(x.actions)).transpose()?;
    tx.execute(insert, params![item_id, "user", x.question, none, now, context, none, none])?;
    tx.execute(insert, params![item_id, "assistant", x.answer, x.based_on, now, none, sources, actions])?;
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

/// Replaces what an answer does on the document (a diagram of it was drawn again).
pub fn set_actions(c: &Connection, id: i64, actions: &[DocAction]) -> Result<()> {
    c.execute("UPDATE item_chat SET actions_json = ?2 WHERE id = ?1", params![id, serde_json::to_string(actions)?])?;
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

    fn plain<'a>(question: &'a str, answer: &'a str, based_on: &'a str) -> Exchange<'a> {
        Exchange { question, context: None, answer, based_on, sources: &[], actions: &[] }
    }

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
        db.with(|c| {
            add_exchange(c, id, &plain("Is the dataset public?", "Yes, on **Zenodo**.", "extracted-text"), 5, 10)
        })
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
    fn an_answer_keeps_what_it_did_on_the_document() {
        let (db, id) = setup();
        let shown =
            DocAction { kind: "show".into(), page: Some(4), quote: "the main result".into(), ..Default::default() };
        let marked = DocAction {
            kind: "highlight".into(),
            page: Some(2),
            quote: "we measure".into(),
            color: "green".into(),
            note: "The method.".into(),
            ..Default::default()
        };
        let actions = [shown, marked];
        let x = Exchange { actions: &actions, ..plain("Where is the main result?", "On page 4.", "full-document") };
        db.with(|c| add_exchange(c, id, &x, 5, 10)).unwrap();
        let msgs = db.with(|c| list(c, id)).unwrap();
        assert!(msgs[0].actions.is_empty());
        assert_eq!(msgs[1].actions, actions);
    }

    #[test]
    fn history_is_capped_to_whole_exchanges() {
        let (db, id) = setup();
        for i in 0..6 {
            db.with(|c| add_exchange(c, id, &plain(&format!("q{i}"), &format!("a{i}"), "abstract"), i, 5)).unwrap();
        }
        let msgs = db.with(|c| list(c, id)).unwrap();
        let contents: Vec<&str> = msgs.iter().map(|m| m.content.as_str()).collect();
        assert_eq!(contents, ["q4", "a4", "q5", "a5"]);
    }

    #[test]
    fn deleting_the_item_deletes_its_conversation() {
        let (db, id) = setup();
        db.with(|c| add_exchange(c, id, &plain("q", "a", "abstract"), 1, 10)).unwrap();
        db.with(|c| items::delete(c, &[id])).unwrap();
        let left: i64 = db.with(|c| Ok(c.query_row("SELECT COUNT(*) FROM item_chat", [], |r| r.get(0))?)).unwrap();
        assert_eq!(left, 0);
    }
}
