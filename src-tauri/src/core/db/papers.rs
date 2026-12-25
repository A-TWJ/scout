//! Papers seen in citation graphs, per topic: their metadata and triage. They are not items;
//! adding one to the topic carries its triage over.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{Paper, TopicId, Triage};

/// Metadata older than this is fetched again; unscored papers this old are dropped.
pub const MAX_AGE_SECS: i64 = 7 * 24 * 3600;

/// A paper as cached for a topic.
#[derive(Debug, Clone)]
pub struct Cached {
    pub work_id: String,
    pub paper: Paper,
    pub triage: Option<Triage>,
    pub fetched_at: i64,
}

/// Stores the papers' metadata (keeping their triage) and drops old unscored ones.
pub fn save(c: &mut Connection, topic: TopicId, papers: &[(String, Paper)], now: i64) -> Result<()> {
    let tx = c.transaction()?;
    {
        let mut st = tx.prepare(
            "INSERT INTO paper_cache (work_id, topic_id, json, fetched_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(topic_id, work_id) DO UPDATE SET json = excluded.json, fetched_at = excluded.fetched_at",
        )?;
        for (id, p) in papers {
            st.execute(params![id, topic, serde_json::to_string(p)?, now])?;
        }
    }
    tx.execute(
        "DELETE FROM paper_cache WHERE topic_id = ?1 AND triage_json IS NULL AND fetched_at < ?2",
        params![topic, now - MAX_AGE_SECS],
    )?;
    tx.commit()?;
    Ok(())
}

fn cached(r: &rusqlite::Row) -> rusqlite::Result<(String, String, Option<String>, i64)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
}

fn decode((work_id, json, triage, fetched_at): (String, String, Option<String>, i64)) -> Option<Cached> {
    Some(Cached {
        work_id,
        paper: serde_json::from_str(&json).ok()?,
        triage: triage.and_then(|t| serde_json::from_str(&t).ok()),
        fetched_at,
    })
}

pub fn get(c: &Connection, topic: TopicId, work_id: &str) -> Result<Option<Cached>> {
    let row = c
        .query_row(
            "SELECT work_id, json, triage_json, fetched_at FROM paper_cache WHERE topic_id = ?1 AND work_id = ?2",
            params![topic, work_id],
            cached,
        )
        .optional()?;
    Ok(row.and_then(decode))
}

/// The cached papers among `ids`, in the order asked; unknown ones are left out.
pub fn get_many(c: &Connection, topic: TopicId, ids: &[String]) -> Result<Vec<Cached>> {
    let mut st = c.prepare(
        "SELECT work_id, json, triage_json, fetched_at FROM paper_cache WHERE topic_id = ?1 AND work_id = ?2",
    )?;
    let mut out = vec![];
    for id in ids {
        if let Some(row) = st.query_row(params![topic, id], cached).optional()? {
            out.extend(decode(row));
        }
    }
    Ok(out)
}

/// The paper's triage for the topic, if it was scored.
pub fn triage(c: &Connection, topic: TopicId, work_id: &str) -> Result<Option<Triage>> {
    Ok(get(c, topic, work_id)?.and_then(|p| p.triage))
}

/// Keeps a paper's triage. The paper must be cached for the topic.
pub fn save_triage(c: &Connection, topic: TopicId, work_id: &str, t: &Triage, now: i64) -> Result<()> {
    c.execute(
        "UPDATE paper_cache SET triage_json = ?3, scored_at = ?4 WHERE topic_id = ?1 AND work_id = ?2",
        params![topic, work_id, serde_json::to_string(t)?, now],
    )?;
    Ok(())
}

// ------------------------------------------------------------------ scores against a paper

/// Scores against a paper not looked at for this long are dropped.
const RELATION_MAX_AGE_SECS: i64 = 180 * 24 * 3600;

/// The triage of papers in relation to the paper a citation graph starts from (`seed`), among
/// `ids`. The seed's own row holds its triage on its own merits. No topic is involved.
pub fn relations(c: &Connection, seed: &str, ids: &[String]) -> Result<Vec<(String, Triage)>> {
    let mut st = c.prepare("SELECT triage_json FROM paper_relation WHERE seed_id = ?1 AND work_id = ?2")?;
    let mut out = vec![];
    for id in ids {
        let json: Option<String> = st.query_row(params![seed, id], |r| r.get(0)).optional()?;
        if let Some(t) = json.and_then(|j| serde_json::from_str(&j).ok()) {
            out.push((id.clone(), t));
        }
    }
    Ok(out)
}

pub fn relation(c: &Connection, seed: &str, work_id: &str) -> Result<Option<Triage>> {
    Ok(relations(c, seed, &[work_id.to_string()])?.into_iter().next().map(|(_, t)| t))
}

/// Keeps a paper's triage in relation to `seed`, and drops scores too old to be asked for again.
pub fn save_relation(c: &Connection, seed: &str, work_id: &str, t: &Triage, now: i64) -> Result<()> {
    c.execute(
        "INSERT INTO paper_relation (seed_id, work_id, triage_json, scored_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(seed_id, work_id) DO UPDATE SET triage_json = excluded.triage_json, scored_at = excluded.scored_at",
        params![seed, work_id, serde_json::to_string(t)?, now],
    )?;
    c.execute("DELETE FROM paper_relation WHERE scored_at < ?1", [now - RELATION_MAX_AGE_SECS])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{topics, Db};
    use crate::models::{NewItem, Topic};

    fn paper(title: &str) -> Paper {
        Paper { item: NewItem { title: title.into(), ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn migration_creates_the_cache() {
        let db = Db::open_in_memory().unwrap();
        let version: i64 = db.with(|c| Ok(c.query_row("PRAGMA user_version", [], |r| r.get(0))?)).unwrap();
        assert_eq!(version, 10);
        let cols: Vec<String> = db
            .with(|c| {
                let mut st = c.prepare("SELECT name FROM pragma_table_info('paper_cache')")?;
                let names = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
                Ok(names)
            })
            .unwrap();
        assert_eq!(cols, ["work_id", "topic_id", "json", "triage_json", "fetched_at", "scored_at"]);
    }

    #[test]
    fn keeps_triage_across_refetch_and_cascades() {
        let db = Db::open_in_memory().unwrap();
        let t = db.with(|c| topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)).unwrap().id;
        let u = db.with(|c| topics::insert(c, &Topic { name: "U".into(), ..Default::default() }, 1)).unwrap().id;
        let papers = vec![("W1".to_string(), paper("One")), ("W2".to_string(), paper("Two"))];
        db.with(|c| save(c, t, &papers, 100)).unwrap();
        let tri = Triage { value: 70, risk: 20, one_liner: "Good".into(), ..Default::default() };
        db.with(|c| save_triage(c, t, "W1", &tri, 101)).unwrap();
        // Refetched metadata keeps the triage; other topics see nothing.
        db.with(|c| save(c, t, &[("W1".to_string(), paper("One, revised"))], 200)).unwrap();
        let one = db.with(|c| get(c, t, "W1")).unwrap().unwrap();
        assert_eq!((one.paper.item.title.as_str(), one.fetched_at), ("One, revised", 200));
        assert_eq!(one.triage.map(|t| t.value), Some(70));
        assert!(db.with(|c| get(c, u, "W1")).unwrap().is_none());
        assert!(db.with(|c| triage(c, t, "W2")).unwrap().is_none());
        let many = db.with(|c| get_many(c, t, &["W2".into(), "W9".into(), "W1".into()])).unwrap();
        assert_eq!(many.iter().map(|p| p.work_id.as_str()).collect::<Vec<_>>(), ["W2", "W1"]);
        // Old unscored papers go; scored ones stay.
        db.with(|c| save(c, t, &[], 200 + MAX_AGE_SECS)).unwrap();
        assert!(db.with(|c| get(c, t, "W2")).unwrap().is_none());
        assert!(db.with(|c| get(c, t, "W1")).unwrap().is_some());
        db.with(|c| topics::delete(c, t)).unwrap();
        assert!(db.with(|c| get(c, t, "W1")).unwrap().is_none());
    }

    #[test]
    fn keeps_scores_against_a_paper_per_seed() {
        let db = Db::open_in_memory().unwrap();
        let tri = |value| Triage { value, risk: 10, ..Default::default() };
        db.with(|c| save_relation(c, "W1", "W2", &tri(80), 100)).unwrap();
        db.with(|c| save_relation(c, "W1", "W1", &tri(60), 100)).unwrap();
        db.with(|c| save_relation(c, "W9", "W2", &tri(20), 100)).unwrap();
        db.with(|c| save_relation(c, "W1", "W2", &tri(85), 101)).unwrap();
        let ask = |seed: &str| {
            let ids = ["W3".to_string(), "W2".into(), "W1".into()];
            let found = db.with(|c| relations(c, seed, &ids)).unwrap();
            found.into_iter().map(|(id, t)| (id, t.value)).collect::<Vec<_>>()
        };
        assert_eq!(ask("W1"), [("W2".to_string(), 85), ("W1".to_string(), 60)]);
        assert_eq!(ask("W9"), [("W2".to_string(), 20)]);
        assert_eq!(db.with(|c| relation(c, "W2", "W1")).unwrap().map(|t| t.value), None);
        // Saving later drops what is too old.
        db.with(|c| save_relation(c, "W5", "W6", &tri(1), 102 + RELATION_MAX_AGE_SECS)).unwrap();
        assert!(ask("W1").is_empty() && ask("W9").is_empty());
    }
}
