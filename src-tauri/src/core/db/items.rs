//! Items: insert with dedupe, filtering for the list view, AI results.

use anyhow::{anyhow, Result};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};

use crate::models::{
    Analysis, Feedback, FeedbackExample, Item, ItemFilter, ItemId, ItemRow, ItemStatus, NewItem, TopicId, Triage,
};

const DEFAULT_LIMIT: u32 = 500;
const MAX_LIMIT: u32 = 5000;

const ITEM_COLS: &str = "id, topic_id, external_id, source_kind, source_label, title, authors, abstract, \
     venue, url, pdf_url, published, fetched_at, doc_path, status, starred, triage_json, analysis_json, \
     value, risk, relevance, priority, analyzed_at, error, feedback";

/// Caps on the feedback examples given to triage, to keep the prompt small.
pub const FEEDBACK_TITLE_CHARS: usize = 120;
pub const FEEDBACK_SUMMARY_CHARS: usize = 160;

/// Normalized title used to catch the same item reported by two sources.
pub fn title_key(title: &str, external_id: &str) -> String {
    let mut out = String::with_capacity(title.len());
    let mut space = false;
    for ch in title.chars().flat_map(|c| c.to_lowercase()) {
        if ch.is_alphanumeric() {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(ch);
        } else {
            space = true;
        }
    }
    // Very short titles ("Update", "News") are not distinctive enough to dedupe on.
    if out.chars().count() < 12 {
        format!("id:{external_id}")
    } else {
        out
    }
}

fn parse_json<T: serde::de::DeserializeOwned>(s: Option<String>) -> Option<T> {
    s.and_then(|s| serde_json::from_str(&s).ok())
}

fn score(v: Option<i64>) -> Option<u8> {
    v.map(|x| x.clamp(0, 100) as u8)
}

fn item_from_row(r: &Row) -> rusqlite::Result<Item> {
    let status: String = r.get(14)?;
    Ok(Item {
        id: r.get(0)?,
        topic_id: r.get(1)?,
        external_id: r.get(2)?,
        source_kind: r.get(3)?,
        source_label: r.get(4)?,
        title: r.get(5)?,
        authors: r.get(6)?,
        abstract_text: r.get(7)?,
        venue: r.get(8)?,
        url: r.get(9)?,
        pdf_url: r.get(10)?,
        published: r.get(11)?,
        fetched_at: r.get(12)?,
        doc_path: r.get(13)?,
        status: ItemStatus::parse(&status),
        starred: r.get::<_, i64>(15)? != 0,
        feedback: r.get::<_, Option<String>>(24)?.as_deref().and_then(Feedback::parse),
        triage: parse_json(r.get(16)?),
        analysis: parse_json(r.get(17)?),
        value: score(r.get(18)?),
        risk: score(r.get(19)?),
        relevance: score(r.get(20)?),
        priority: r.get(21)?,
        analyzed_at: r.get(22)?,
        error: r.get(23)?,
    })
}

fn search_text(item: &Item) -> String {
    let mut parts: Vec<&str> = vec![&item.title, &item.authors, &item.venue, &item.source_label, &item.source_kind];
    if let Some(t) = &item.triage {
        parts.push(&t.one_liner);
        parts.extend(t.tags.iter().map(String::as_str));
    }
    if let Some(a) = &item.analysis {
        parts.push(&a.tldr);
        parts.extend(a.tags.iter().map(String::as_str));
    }
    parts.join("\n").to_lowercase()
}

/// Inserts new items, skipping duplicates. Returns the ids of the rows actually inserted.
pub fn insert_new(c: &mut Connection, topic_id: TopicId, items: &[NewItem], now: i64) -> Result<Vec<ItemId>> {
    let tx = c.transaction()?;
    let mut ids = Vec::new();
    {
        let mut st = tx.prepare(
            "INSERT OR IGNORE INTO items (topic_id, external_id, title_key, source_kind, source_label, title,
                 authors, abstract, venue, url, pdf_url, published, fetched_at, search_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        )?;
        for n in items {
            if n.external_id.trim().is_empty() || n.title.trim().is_empty() {
                continue;
            }
            let probe = Item {
                title: n.title.clone(),
                authors: n.authors.clone(),
                venue: n.venue.clone(),
                source_label: n.source_label.clone(),
                source_kind: n.source_kind.clone(),
                ..Default::default()
            };
            let changed = st.execute(params![
                topic_id,
                n.external_id.trim(),
                title_key(&n.title, &n.external_id),
                n.source_kind,
                n.source_label,
                n.title.trim(),
                n.authors,
                n.abstract_text,
                n.venue,
                n.url,
                n.pdf_url.as_deref().filter(|s| !s.is_empty()),
                n.published.as_deref().filter(|s| !s.is_empty()),
                now,
                search_text(&probe),
            ])?;
            if changed > 0 {
                ids.push(tx.last_insert_rowid());
            }
        }
    }
    tx.commit()?;
    Ok(ids)
}

pub fn get(c: &Connection, id: ItemId) -> Result<Option<Item>> {
    let sql = format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1");
    Ok(c.query_row(&sql, [id], item_from_row).optional()?)
}

pub fn require(c: &Connection, id: ItemId) -> Result<Item> {
    get(c, id)?.ok_or_else(|| anyhow!("item {id} not found"))
}

/// Items in the order of `ids`; missing ids are skipped.
pub fn get_many(c: &Connection, ids: &[ItemId]) -> Result<Vec<Item>> {
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(it) = get(c, *id)? {
            out.push(it);
        }
    }
    Ok(out)
}

fn escape_like(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('%');
    for ch in s.chars() {
        if matches!(ch, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

fn row_from_item(it: Item) -> ItemRow {
    let analyzed = it.analysis.is_some();
    let one_liner = it
        .triage
        .as_ref()
        .map(|t| t.one_liner.clone())
        .filter(|s| !s.is_empty())
        .or_else(|| it.analysis.as_ref().map(|a| a.tldr.clone()).filter(|s| !s.is_empty()));
    let tags = match (&it.analysis, &it.triage) {
        (Some(a), _) if !a.tags.is_empty() => a.tags.clone(),
        (_, Some(t)) => t.tags.clone(),
        _ => vec![],
    };
    ItemRow {
        id: it.id,
        topic_id: it.topic_id,
        title: it.title,
        authors: it.authors,
        source_kind: it.source_kind,
        source_label: it.source_label,
        venue: it.venue,
        url: it.url,
        published: it.published,
        fetched_at: it.fetched_at,
        status: it.status,
        starred: it.starred,
        feedback: it.feedback,
        value: it.value,
        risk: it.risk,
        relevance: it.relevance,
        scores_from_triage: !analyzed && it.triage.is_some(),
        priority: it.priority,
        one_liner,
        tags,
        has_doc: it.doc_path.is_some(),
        analyzed,
        error: it.error,
    }
}

/// Builds the WHERE / ORDER BY / LIMIT part of the list query.
fn filter_sql(f: &ItemFilter) -> (String, Vec<SqlValue>) {
    let mut wh: Vec<String> = vec![];
    let mut args: Vec<SqlValue> = vec![];
    if let Some(t) = f.topic_id {
        args.push(SqlValue::Integer(t));
        wh.push(format!("topic_id = ?{}", args.len()));
    }
    match f.view.as_str() {
        "unread" => wh.push("status = 'new'".into()),
        "starred" => wh.push("starred = 1".into()),
        "must-read" => wh.push("priority = 'must-read' AND status != 'archived'".into()),
        "analyzed" => wh.push("analysis_json IS NOT NULL AND status != 'archived'".into()),
        "not-analyzed" => wh.push("analysis_json IS NULL AND status != 'archived'".into()),
        "liked" => wh.push("feedback = 'up'".into()),
        "disliked" => wh.push("feedback = 'down'".into()),
        "archived" => wh.push("status = 'archived'".into()),
        _ => wh.push("status != 'archived'".into()),
    }
    if let Some(v) = f.min_value.filter(|v| *v > 0) {
        args.push(SqlValue::Integer(v as i64));
        wh.push(format!("value >= ?{}", args.len()));
    }
    if let Some(r) = f.max_risk.filter(|r| *r < 100) {
        args.push(SqlValue::Integer(r as i64));
        wh.push(format!("risk <= ?{}", args.len()));
    }
    if let Some(q) = &f.search {
        for word in q.split_whitespace() {
            args.push(SqlValue::Text(escape_like(&word.to_lowercase())));
            wh.push(format!("search_text LIKE ?{} ESCAPE '\\'", args.len()));
        }
    }
    let order = match f.sort.as_str() {
        "fetched" => "fetched_at DESC, id DESC",
        "value" => "value IS NULL, value DESC, fetched_at DESC, id DESC",
        "risk" => "risk IS NULL, risk ASC, fetched_at DESC, id DESC",
        _ => "COALESCE(published, date(fetched_at, 'unixepoch')) DESC, fetched_at DESC, id DESC",
    };
    let limit = f.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    let offset = f.offset.unwrap_or(0);
    let sql = format!("WHERE {} ORDER BY {order} LIMIT {limit} OFFSET {offset}", wh.join(" AND "));
    (sql, args)
}

pub fn list(c: &Connection, f: &ItemFilter) -> Result<Vec<ItemRow>> {
    let (tail, args) = filter_sql(f);
    let sql = format!("SELECT {ITEM_COLS} FROM items {tail}");
    let mut st = c.prepare(&sql)?;
    let rows = st.query_map(params_from_iter(args), item_from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().map(row_from_item).collect())
}

fn in_list(ids: &[ItemId]) -> String {
    ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",")
}

pub fn set_status(c: &Connection, ids: &[ItemId], status: ItemStatus) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    c.execute(&format!("UPDATE items SET status = ?1 WHERE id IN ({})", in_list(ids)), [status.as_str()])?;
    Ok(())
}

pub fn set_starred(c: &Connection, id: ItemId, starred: bool) -> Result<()> {
    c.execute("UPDATE items SET starred = ?1 WHERE id = ?2", params![starred as i64, id])?;
    Ok(())
}

/// Sets or clears (None) the reader's reaction to these items.
pub fn set_feedback(c: &Connection, ids: &[ItemId], feedback: Option<Feedback>, now: i64) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let at = feedback.map(|_| now);
    c.execute(
        &format!("UPDATE items SET feedback = ?1, feedback_at = ?2 WHERE id IN ({})", in_list(ids)),
        params![feedback.map(|f| f.as_str()), at],
    )?;
    Ok(())
}

/// The most recently rated items of one topic: up to `per_kind` liked and `per_kind` disliked,
/// with titles and summaries truncated. Liked examples come first.
pub fn feedback_examples(c: &Connection, topic_id: TopicId, per_kind: usize) -> Result<Vec<FeedbackExample>> {
    let mut st = c.prepare(&format!(
        "SELECT {ITEM_COLS} FROM items WHERE topic_id = ?1 AND feedback = ?2
         ORDER BY feedback_at DESC, id DESC LIMIT ?3"
    ))?;
    let mut out = Vec::new();
    for kind in [Feedback::Up, Feedback::Down] {
        let rows = st
            .query_map(params![topic_id, kind.as_str(), per_kind as i64], item_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        out.extend(rows.into_iter().map(|it| FeedbackExample {
            feedback: kind,
            title: clip(&it.title, FEEDBACK_TITLE_CHARS),
            summary: clip(&example_summary(&it), FEEDBACK_SUMMARY_CHARS),
        }));
    }
    Ok(out)
}

fn example_summary(it: &Item) -> String {
    let triage = it.triage.as_ref().map(|t| t.one_liner.as_str());
    let tldr = it.analysis.as_ref().map(|a| a.tldr.as_str());
    [triage, tldr, Some(it.abstract_text.as_str())]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
        .unwrap_or_default()
        .to_string()
}

/// One line, at most `max` characters, with an ellipsis when cut.
fn clip(s: &str, max: usize) -> String {
    let line = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= max {
        return line;
    }
    let cut: String = line.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

pub fn delete(c: &Connection, ids: &[ItemId]) -> Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let list = in_list(ids);
    let mut st = c.prepare(&format!("SELECT doc_path FROM items WHERE id IN ({list}) AND doc_path IS NOT NULL"))?;
    let docs = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    c.execute(&format!("DELETE FROM items WHERE id IN ({list})"), [])?;
    Ok(docs)
}

pub fn mark_all_read(c: &Connection, topic_id: Option<TopicId>) -> Result<()> {
    match topic_id {
        Some(t) => c.execute("UPDATE items SET status = 'read' WHERE status = 'new' AND topic_id = ?1", [t])?,
        None => c.execute("UPDATE items SET status = 'read' WHERE status = 'new'", [])?,
    };
    Ok(())
}

/// Topic of each of these items (deduplicated).
pub fn topics_of(c: &Connection, ids: &[ItemId]) -> Result<Vec<TopicId>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let mut st = c.prepare(&format!("SELECT DISTINCT topic_id FROM items WHERE id IN ({})", in_list(ids)))?;
    let rows = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Best available scores: the deep analysis wins over triage.
pub fn derive_scores(t: Option<&Triage>, a: Option<&Analysis>) -> (Option<u8>, Option<u8>, Option<u8>, Option<String>) {
    match (a, t) {
        (Some(a), _) => (
            Some(a.value.min(100)),
            Some(a.risk.min(100)),
            Some(a.relevance.min(100)),
            Some(a.read_priority.clone()).filter(|p| !p.is_empty()),
        ),
        (None, Some(t)) => (Some(t.value.min(100)), Some(t.risk.min(100)), Some(t.relevance.min(100)), None),
        _ => (None, None, None, None),
    }
}

fn store_scores(c: &Connection, mut item: Item) -> Result<Item> {
    let (value, risk, relevance, priority) = derive_scores(item.triage.as_ref(), item.analysis.as_ref());
    item.value = value;
    item.risk = risk;
    item.relevance = relevance;
    item.priority = priority;
    c.execute(
        "UPDATE items SET triage_json = ?1, analysis_json = ?2, value = ?3, risk = ?4, relevance = ?5,
                          priority = ?6, analyzed_at = ?7, error = NULL, search_text = ?8
         WHERE id = ?9",
        params![
            item.triage.as_ref().map(serde_json::to_string).transpose()?,
            item.analysis.as_ref().map(serde_json::to_string).transpose()?,
            item.value,
            item.risk,
            item.relevance,
            item.priority,
            item.analyzed_at,
            search_text(&item),
            item.id,
        ],
    )?;
    item.error = None;
    Ok(item)
}

pub fn save_triage(c: &Connection, id: ItemId, t: &Triage) -> Result<Item> {
    let mut item = require(c, id)?;
    item.triage = Some(t.clone());
    store_scores(c, item)
}

pub fn save_analysis(c: &Connection, id: ItemId, a: &Analysis, now: i64) -> Result<Item> {
    let mut item = require(c, id)?;
    item.analysis = Some(a.clone());
    item.analyzed_at = Some(now);
    store_scores(c, item)
}

pub fn set_error(c: &Connection, id: ItemId, error: Option<&str>) -> Result<()> {
    c.execute("UPDATE items SET error = ?1 WHERE id = ?2", params![error, id])?;
    Ok(())
}

pub fn set_doc_path(c: &Connection, id: ItemId, path: Option<&str>) -> Result<()> {
    c.execute("UPDATE items SET doc_path = ?1 WHERE id = ?2", params![path, id])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{topics, Db};
    use crate::models::Topic;

    fn new_item(id: &str, title: &str) -> NewItem {
        NewItem {
            external_id: id.into(),
            source_kind: "arxiv".into(),
            source_label: "arXiv".into(),
            title: title.into(),
            authors: "Ada Lovelace".into(),
            venue: "ISCA".into(),
            published: Some("2026-01-02".into()),
            ..Default::default()
        }
    }

    fn setup() -> (Db, TopicId) {
        let db = Db::open_in_memory().unwrap();
        let t = db.with(|c| topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)).unwrap();
        (db, t.id)
    }

    #[test]
    fn title_key_normalizes() {
        assert_eq!(title_key("Fast  RISC-V: Vectors!", "x"), "fast risc v vectors");
        assert_eq!(title_key("News", "hn:1"), "id:hn:1");
    }

    #[test]
    fn dedupes_by_external_id_and_title() {
        let (db, t) = setup();
        let a = new_item("arxiv:1", "A Study of Out-of-Order Cores");
        let b = new_item("doi:10.1/x", "A study of out of order cores"); // same title, other source
        let c2 = new_item("arxiv:2", "Something Entirely Different Here");
        let ids = db.with(|c| insert_new(c, t, &[a.clone(), b, c2], 10)).unwrap();
        assert_eq!(ids.len(), 2);
        let again = db.with(|c| insert_new(c, t, &[a], 11)).unwrap();
        assert!(again.is_empty());
    }

    #[test]
    fn filters_views_scores_and_search() {
        let (db, t) = setup();
        let ids = db
            .with(|c| {
                insert_new(
                    c,
                    t,
                    &[
                        new_item("a", "Vector extensions for embedded cores"),
                        new_item("b", "Branch predictors revisited in 2026"),
                        new_item("c", "Cache coherence at scale for chiplets"),
                    ],
                    100,
                )
            })
            .unwrap();
        let tri = Triage {
            value: 80,
            risk: 20,
            relevance: 90,
            tags: vec!["simd".into()],
            one_liner: "Great".into(),
            ..Default::default()
        };
        db.with(|c| save_triage(c, ids[0], &tri)).unwrap();
        let an = Analysis {
            value: 30,
            risk: 70,
            relevance: 40,
            read_priority: "must-read".into(),
            tldr: "chiplet stuff".into(),
            ..Default::default()
        };
        db.with(|c| save_analysis(c, ids[2], &an, 200)).unwrap();
        db.with(|c| set_status(c, &[ids[1]], ItemStatus::Archived)).unwrap();

        let list = |f: ItemFilter| db.with(|c| list(c, &f)).unwrap();
        assert_eq!(list(ItemFilter { view: "all".into(), ..Default::default() }).len(), 2);
        assert_eq!(list(ItemFilter { view: "archived".into(), ..Default::default() }).len(), 1);
        let mr = list(ItemFilter { view: "must-read".into(), ..Default::default() });
        assert_eq!(mr.len(), 1);
        assert_eq!(mr[0].value, Some(30));
        assert!(!mr[0].scores_from_triage);
        let hv = list(ItemFilter { min_value: Some(50), ..Default::default() });
        assert_eq!(hv.len(), 1);
        assert!(hv[0].scores_from_triage);
        assert_eq!(hv[0].tags, vec!["simd".to_string()]);
        assert_eq!(list(ItemFilter { max_risk: Some(50), ..Default::default() }).len(), 1);
        // every word must match, across title, tags and summaries
        assert_eq!(list(ItemFilter { search: Some("vector SIMD".into()), ..Default::default() }).len(), 1);
        assert_eq!(list(ItemFilter { search: Some("chiplet lovelace".into()), ..Default::default() }).len(), 1);
        assert_eq!(list(ItemFilter { search: Some("vector chiplet".into()), ..Default::default() }).len(), 0);
        assert_eq!(list(ItemFilter { search: Some("100%".into()), ..Default::default() }).len(), 0);
        let by_value = list(ItemFilter { sort: "value".into(), ..Default::default() });
        assert_eq!(by_value[0].id, ids[0]);
        let paged = list(ItemFilter { limit: Some(1), offset: Some(1), ..Default::default() });
        assert_eq!(paged.len(), 1);

        let stats = db.with(|c| topics::stats(c)).unwrap();
        assert_eq!(stats[0].total, 2);
        assert_eq!(stats[0].must_read, 1);
    }

    #[test]
    fn feedback_round_trip_and_views() {
        let (db, t) = setup();
        let ids = db
            .with(|c| {
                insert_new(
                    c,
                    t,
                    &[
                        new_item("a", "Vector extensions for embedded cores"),
                        new_item("b", "Branch predictors revisited in 2026"),
                    ],
                    1,
                )
            })
            .unwrap();
        assert_eq!(db.with(|c| require(c, ids[0])).unwrap().feedback, None);

        db.with(|c| set_feedback(c, &[ids[0]], Some(Feedback::Up), 5)).unwrap();
        db.with(|c| set_feedback(c, &[ids[1]], Some(Feedback::Down), 6)).unwrap();
        assert_eq!(db.with(|c| require(c, ids[0])).unwrap().feedback, Some(Feedback::Up));
        let list = |view: &str| db.with(|c| list(c, &ItemFilter { view: view.into(), ..Default::default() })).unwrap();
        let liked = list("liked");
        assert_eq!((liked.len(), liked[0].id, liked[0].feedback), (1, ids[0], Some(Feedback::Up)));
        assert_eq!(list("disliked")[0].id, ids[1]);

        db.with(|c| set_feedback(c, &ids, None, 7)).unwrap();
        assert_eq!(db.with(|c| require(c, ids[1])).unwrap().feedback, None);
        assert!(list("liked").is_empty() && list("disliked").is_empty());
        let unset: Option<i64> = db
            .with(|c| Ok(c.query_row("SELECT feedback_at FROM items WHERE id = ?1", [ids[1]], |r| r.get(0))?))
            .unwrap();
        assert_eq!(unset, None);
    }

    #[test]
    fn feedback_examples_are_bounded_recent_and_topic_scoped() {
        let (db, t) = setup();
        let other =
            db.with(|c| topics::insert(c, &Topic { name: "Other".into(), ..Default::default() }, 1)).unwrap().id;
        let many: Vec<NewItem> = (0..12)
            .map(|i| new_item(&format!("x{i}"), &format!("Liked paper number {i} {}", "z".repeat(200))))
            .collect();
        let ids = db.with(|c| insert_new(c, t, &many, 1)).unwrap();
        for (i, id) in ids.iter().enumerate() {
            db.with(|c| set_feedback(c, &[*id], Some(Feedback::Up), 100 + i as i64)).unwrap();
        }
        let tri = Triage {
            one_liner: "A   short
summary."
                .into(),
            ..Default::default()
        };
        db.with(|c| save_triage(c, ids[11], &tri)).unwrap();
        let down = db.with(|c| insert_new(c, t, &[new_item("d", "Disliked thing about finance")], 1)).unwrap();
        db.with(|c| set_feedback(c, &down, Some(Feedback::Down), 50)).unwrap();
        let foreign = db.with(|c| insert_new(c, other, &[new_item("f", "Other topic's favourite item")], 1)).unwrap();
        db.with(|c| set_feedback(c, &foreign, Some(Feedback::Up), 999)).unwrap();

        let ex = db.with(|c| feedback_examples(c, t, 8)).unwrap();
        assert_eq!(ex.len(), 9);
        assert!(ex[..8].iter().all(|e| e.feedback == Feedback::Up));
        assert_eq!(ex[8].feedback, Feedback::Down);
        assert_eq!(ex[8].title, "Disliked thing about finance");
        // newest first, summary from triage, long titles clipped
        assert!(ex[0].title.starts_with("Liked paper number 11"));
        assert_eq!(ex[0].summary, "A short summary.");
        assert_eq!(ex[0].title.chars().count(), FEEDBACK_TITLE_CHARS);
        assert!(ex[0].title.ends_with('…'));
        assert!(ex.iter().all(|e| !e.title.contains("Other topic")));

        let theirs = db.with(|c| feedback_examples(c, other, 8)).unwrap();
        assert_eq!(theirs.len(), 1);
        assert!(db.with(|c| feedback_examples(c, t + other + 1, 8)).unwrap().is_empty());
    }
}
