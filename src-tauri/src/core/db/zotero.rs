//! Items sent to Zotero: the Zotero item each one became, so it is not sent twice.

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::ItemId;

/// Records (or replaces) the Zotero item an item was sent as.
pub fn record(c: &Connection, item: ItemId, user_id: u64, key: &str, now: i64) -> Result<()> {
    c.execute(
        "INSERT INTO zotero_items (item_id, user_id, item_key, sent_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(item_id) DO UPDATE SET user_id = excluded.user_id, item_key = excluded.item_key,
         sent_at = excluded.sent_at",
        params![item, user_id as i64, key, now],
    )?;
    Ok(())
}

/// The Zotero keys of those of `ids` that were sent before.
pub fn keys_of(c: &Connection, ids: &[ItemId]) -> Result<HashMap<ItemId, String>> {
    let mut st = c.prepare("SELECT item_key FROM zotero_items WHERE item_id = ?1")?;
    let mut out = HashMap::new();
    for id in ids {
        let mut rows = st.query([id])?;
        if let Some(r) = rows.next()? {
            out.insert(*id, r.get(0)?);
        }
    }
    Ok(out)
}

/// Forgets everything sent to other Zotero accounts (after the key changes to a new user).
pub fn forget_other_users(c: &Connection, user_id: u64) -> Result<()> {
    c.execute("DELETE FROM zotero_items WHERE user_id != ?1", [user_id as i64])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{items, topics, Db};
    use crate::models::{ItemFilter, NewItem, Topic};

    #[test]
    fn record_replace_and_cascade() {
        let db = Db::open_in_memory().unwrap();
        let t = db.with(|c| topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)).unwrap();
        let new = |id: &str, title: &str| NewItem {
            external_id: id.into(),
            source_kind: "rss".into(),
            title: title.into(),
            ..Default::default()
        };
        let ins = db
            .with(|c| {
                items::insert_new(c, t.id, &[new("a", "First distinct title"), new("b", "Second distinct title")], 1)
            })
            .unwrap();
        let (a, b) = (ins.new[0], ins.new[1]);
        let rows = db.with(|c| items::list(c, &ItemFilter::default())).unwrap();
        assert!(rows.iter().all(|r| !r.in_zotero));

        db.with(|c| record(c, a, 7, "AAAA1111", 10)).unwrap();
        db.with(|c| record(c, a, 7, "BBBB2222", 11)).unwrap();
        assert_eq!(db.with(|c| keys_of(c, &[a, b])).unwrap(), HashMap::from([(a, "BBBB2222".to_string())]));
        assert_eq!(db.with(|c| items::require(c, a)).unwrap().zotero_key.as_deref(), Some("BBBB2222"));
        let rows = db.with(|c| items::list(c, &ItemFilter::default())).unwrap();
        assert!(rows.iter().find(|r| r.id == a).unwrap().in_zotero);

        db.with(|c| record(c, b, 8, "CCCC3333", 12)).unwrap();
        db.with(|c| forget_other_users(c, 8)).unwrap();
        assert_eq!(db.with(|c| keys_of(c, &[a, b])).unwrap().len(), 1);

        db.with(|c| items::delete(c, &[b])).unwrap();
        assert!(db.with(|c| keys_of(c, &[a, b])).unwrap().is_empty());
    }
}
