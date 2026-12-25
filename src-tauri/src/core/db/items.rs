//! Items: insert with dedupe and grouping of copies, filtering for the list view, AI results.

use anyhow::{anyhow, Result};
use rusqlite::types::Value as SqlValue;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row, Transaction};

use crate::core::grouping::{self, GroupIndex};
use crate::models::{
    Analysis, Feedback, FeedbackExample, InboxRef, Item, ItemCopy, ItemFilter, ItemId, ItemRow, ItemStatus, NewItem,
    TopicId, Triage,
};
use crate::sources::{self, WorkRef};

const DEFAULT_LIMIT: u32 = 500;
const MAX_LIMIT: u32 = 5000;

const ITEM_COLS: &str = "id, topic_id, external_id, source_kind, source_label, title, authors, abstract, \
     venue, url, pdf_url, published, fetched_at, doc_path, status, starred, triage_json, analysis_json, \
     value, risk, relevance, priority, analyzed_at, error, feedback, duplicate_of, \
     (SELECT z.item_key FROM zotero_items z WHERE z.item_id = items.id)";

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
        duplicate_of: r.get(25)?,
        also_on: vec![],
        zotero_key: r.get(26)?,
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

/// What [`insert_new`] stored.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Inserted {
    /// New primary items, in insertion order: these are triaged, analyzed and notified.
    pub new: Vec<ItemId>,
    /// Copies linked to an existing or new primary.
    pub linked: usize,
}

/// Every item of the topic (primaries and copies), indexed for grouping.
fn group_index(tx: &Transaction, topic_id: TopicId) -> Result<GroupIndex> {
    let mut st = tx.prepare(
        "SELECT id, duplicate_of, external_id, source_kind, source_label, title, url, pdf_url, published,
                CASE WHEN source_kind = 'reddit' THEN abstract ELSE '' END
         FROM items WHERE topic_id = ?1 ORDER BY id",
    )?;
    let mut index = GroupIndex::default();
    let mut rows = st.query([topic_id])?;
    while let Some(r) = rows.next()? {
        let id: ItemId = r.get(0)?;
        let primary: Option<ItemId> = r.get(1)?;
        let n = NewItem {
            external_id: r.get(2)?,
            source_kind: r.get(3)?,
            source_label: r.get(4)?,
            title: r.get(5)?,
            url: r.get(6)?,
            pdf_url: r.get(7)?,
            published: r.get(8)?,
            abstract_text: r.get(9)?,
            ..Default::default()
        };
        index.add(id, primary.unwrap_or(id), grouping::signature(&n));
    }
    Ok(index)
}

/// Inserts new items, skipping ones already stored and linking copies of the same work or
/// story to their primary (see [`grouping`]).
///
/// The first item seen stays the primary. Within one call, papers (research sources) are
/// inserted before other items, so a paper rather than a link to it becomes the primary.
/// An item whose id is already stored for another source kind (arXiv and Semantic Scholar
/// both report "arxiv:...") is kept as a copy under "<id>@<kind>". An item whose title is
/// already taken but that cannot be linked is skipped when it comes from the same source (as
/// before grouping existed) and stored as its own item otherwise.
pub fn insert_new(c: &mut Connection, topic_id: TopicId, items: &[NewItem], now: i64) -> Result<Inserted> {
    let tx = c.transaction()?;
    let mut index = group_index(&tx, topic_id)?;
    let research = sources::research_kinds();
    let mut order: Vec<&NewItem> = items.iter().collect();
    order.sort_by_key(|n| !research.contains(&n.source_kind));
    let mut out = Inserted::default();
    {
        let mut st = tx.prepare(
            "INSERT OR IGNORE INTO items (topic_id, external_id, title_key, source_kind, source_label, title,
                 authors, abstract, venue, url, pdf_url, published, fetched_at, search_text, duplicate_of)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        )?;
        let mut by_id =
            tx.prepare("SELECT id, source_kind, duplicate_of FROM items WHERE topic_id = ?1 AND external_id = ?2")?;
        let mut by_title =
            tx.prepare("SELECT source_kind, source_label FROM items WHERE topic_id = ?1 AND title_key = ?2")?;
        let mut fill_pdf =
            tx.prepare("UPDATE items SET pdf_url = ?1 WHERE id = ?2 AND (pdf_url IS NULL OR pdf_url = '')")?;
        let mut moved_out = tx.prepare(
            "SELECT EXISTS (SELECT 1 FROM moved_out
                            WHERE topic_id = ?1 AND (external_id = ?2 OR (title_key != '' AND title_key = ?3)))",
        )?;
        for n in order {
            let ext = n.external_id.trim();
            if ext.is_empty() || n.title.trim().is_empty() {
                continue;
            }
            // The reader moved it out of this topic or deleted it: a scan does not bring it back.
            if moved_out.query_row(params![topic_id, ext, title_key(&n.title, ext)], |r| r.get::<_, bool>(0))? {
                continue;
            }
            let sig = grouping::signature(n);
            let existing: Option<(ItemId, String, Option<ItemId>)> =
                by_id.query_row(params![topic_id, ext], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).optional()?;
            let (stored_ext, key, primary) = match existing {
                Some((id, kind, _)) if kind == n.source_kind => {
                    // Seen before: only a PDF link it lacked is new (a feed that now gives one).
                    if let Some(pdf) = n.pdf_url.as_deref().filter(|s| !s.trim().is_empty()) {
                        fill_pdf.execute(params![pdf, id])?;
                    }
                    continue;
                }
                Some((id, _, dup)) => {
                    let copy = grouping::copy_external_id(ext, &n.source_kind);
                    let key = format!("copy:{copy}");
                    (copy, key, Some(dup.unwrap_or(id)))
                }
                None => match index.find(&sig) {
                    Some((primary, _)) => (ext.to_string(), format!("copy:{ext}"), Some(primary)),
                    None => {
                        let key = title_key(&n.title, ext);
                        let taken: Option<(String, String)> =
                            by_title.query_row(params![topic_id, key], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
                        match taken {
                            Some((kind, label)) if kind == n.source_kind && label == n.source_label => continue,
                            Some(_) => (ext.to_string(), format!("id:{ext}"), None),
                            None => (ext.to_string(), key, None),
                        }
                    }
                },
            };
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
                stored_ext,
                key,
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
                primary,
            ])?;
            if changed == 0 {
                continue;
            }
            let id = tx.last_insert_rowid();
            index.add(id, primary.unwrap_or(id), sig);
            match primary {
                Some(_) => out.linked += 1,
                None => out.new.push(id),
            }
        }
    }
    tx.commit()?;
    Ok(out)
}

/// Where these ids are stored, as items or as copies ("<id>@<kind>"), in every topic or in
/// one: pairs of the id asked for and its primary item, at most one per id and topic.
pub fn find_by_external_ids(
    c: &Connection,
    ids: &[String],
    topic_id: Option<TopicId>,
) -> Result<Vec<(String, InboxRef)>> {
    // "<id>@" <= copy id < "<id>A", as '@' and 'A' are neighbours in ASCII.
    let mut st = c.prepare(
        "SELECT p.id, p.topic_id, p.value, p.risk
         FROM items i JOIN items p ON p.id = COALESCE(i.duplicate_of, i.id)
         WHERE (i.external_id = ?1 OR (i.external_id >= ?1 || '@' AND i.external_id < ?1 || 'A'))
           AND (?2 IS NULL OR i.topic_id = ?2)
         ORDER BY p.id",
    )?;
    let mut out: Vec<(String, InboxRef)> = vec![];
    for ext in ids.iter().map(|e| e.trim()).filter(|e| !e.is_empty()) {
        let found = st
            .query_map(params![ext, topic_id], |r| {
                Ok(InboxRef {
                    item_id: r.get(0)?,
                    topic_id: r.get(1)?,
                    value: score(r.get(2)?),
                    risk: score(r.get(3)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for f in found {
            if !out.iter().any(|(e, x)| e == ext && x.topic_id == f.topic_id) {
                out.push((ext.to_string(), f));
            }
        }
    }
    Ok(out)
}

/// The primary item a new item matches in the topic: by its id (or copy id), else by title.
pub fn primary_of(c: &Connection, topic_id: TopicId, n: &NewItem) -> Result<Option<ItemId>> {
    let ext = n.external_id.trim().to_string();
    if let Some((_, r)) = find_by_external_ids(c, std::slice::from_ref(&ext), Some(topic_id))?.into_iter().next() {
        return Ok(Some(r.item_id));
    }
    Ok(c.query_row(
        "SELECT COALESCE(duplicate_of, id) FROM items WHERE topic_id = ?1 AND title_key = ?2",
        params![topic_id, title_key(&n.title, &ext)],
        |r| r.get(0),
    )
    .optional()?)
}

/// The copies of an item, oldest first.
pub fn copies_of(c: &Connection, id: ItemId) -> Result<Vec<ItemCopy>> {
    let mut st = c.prepare(
        "SELECT id, source_kind, source_label, title, url, external_id, abstract
         FROM items WHERE duplicate_of = ?1 ORDER BY id",
    )?;
    let rows = st
        .query_map([id], |r| {
            let kind: String = r.get(1)?;
            let url: String = r.get(4)?;
            let ext: String = r.get(5)?;
            let abs: String = r.get(6)?;
            Ok(ItemCopy {
                id: r.get(0)?,
                source_label: r.get(2)?,
                title: r.get(3)?,
                url: grouping::copy_link(&kind, &ext, &url),
                note: grouping::copy_note(&kind, &abs),
                source_kind: kind,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// One item with its copies.
pub fn get(c: &Connection, id: ItemId) -> Result<Option<Item>> {
    let sql = format!("SELECT {ITEM_COLS} FROM items WHERE id = ?1");
    let Some(mut item) = c.query_row(&sql, [id], item_from_row).optional()? else {
        return Ok(None);
    };
    item.also_on = copies_of(c, id)?;
    Ok(Some(item))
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

fn row_from_item(it: Item, also_on: Vec<String>) -> ItemRow {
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
        also_on,
        in_zotero: it.zotero_key.is_some(),
    }
}

/// How long an item that was never scored counts as unfinished. Older ones are a backlog the
/// reader may never have meant to score (a topic set up before any AI provider, automatic triage
/// turned on later): they are left alone.
pub const UNSCORED_DAYS: i64 = 30;

/// Items whose scoring or analysis did not finish: those that kept an error another run may
/// clear, and those found lately and never scored in a place that scores what comes in. On the
/// `items` table, without an alias.
const UNFINISHED: &str = "(error IS NOT NULL AND error_kind < 2) OR (error IS NULL AND triage_json IS NULL \
     AND analysis_json IS NULL AND fetched_at >= CAST(strftime('%s', 'now') AS INTEGER) - 30 * 86400 AND topic_id IN \
     (SELECT id FROM topics WHERE COALESCE(json_extract(json, '$.automation.autoTriage'), 1) != 0))";

/// What a scan tries again on its own.
#[derive(Debug, Clone, Copy)]
pub struct AutoRetry {
    /// Whether the topic triages, and analyzes, on its own: only that work is tried again.
    pub triage: bool,
    pub analysis: bool,
    /// A failed triage, or analysis, is tried again while it failed fewer times in a row.
    pub triage_tries: u32,
    pub analysis_tries: u32,
    /// Only items found since then (Unix seconds).
    pub since: i64,
    /// At most this many, the newest first.
    pub limit: u32,
}

/// The stored id a search names when it is a DOI, an arXiv or OpenAlex id, or a link to one,
/// a publisher's page that carries the DOI included ("doi:…", "arxiv:…", "openalex:W…").
fn searched_id(q: &str) -> Option<String> {
    match sources::parse_work_ref(q)? {
        WorkRef::Doi(doi) => Some(sources::util::doi_external_id(&doi)),
        WorkRef::OpenAlex(id) => Some(format!("openalex:{id}")),
        WorkRef::Pmid(id) => Some(format!("pubmed:{id}")),
        WorkRef::Title(t) => sources::doi_in_link(&t).map(|doi| sources::util::doi_external_id(&doi)),
    }
}

/// Builds the WHERE / ORDER BY / LIMIT part of the list query.
fn filter_sql(f: &ItemFilter) -> (String, Vec<SqlValue>) {
    // Copies are shown on their primary, never as rows of their own.
    let mut wh: Vec<String> = vec!["duplicate_of IS NULL".into()];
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
        "unfinished" => wh.push(format!("({UNFINISHED}) AND status != 'archived'")),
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
    if let Some(q) = f.search.as_deref().filter(|q| !q.trim().is_empty()) {
        let mut words: Vec<String> = vec![];
        // Each word is looked for in the item's own text and in what the reader highlighted
        // or noted on its document.
        for word in q.split_whitespace() {
            args.push(SqlValue::Text(escape_like(&word.to_lowercase())));
            let n = args.len();
            words.push(format!(
                "(search_text LIKE ?{n} ESCAPE '\\' OR EXISTS (SELECT 1 FROM annotations a WHERE a.item_id = items.id \
                 AND (lower(a.quote) LIKE ?{n} ESCAPE '\\' OR lower(a.comment) LIKE ?{n} ESCAPE '\\')))"
            ));
        }
        let mut clause = words.join(" AND ");
        // A DOI, an arXiv id or a link to either finds the paper it names, whichever source
        // reported it: by its id (or a copy's "<id>@<kind>"), else by a link that carries it.
        if let Some(id) = searched_id(q) {
            args.push(SqlValue::Text(id.clone()));
            let ext = args.len();
            let mut named =
                format!("external_id = ?{ext} OR (external_id >= ?{ext} || '@' AND external_id < ?{ext} || 'A')");
            // A DOI or arXiv id is long enough to look for inside links; "W3" would match any.
            if let Some((_, bare)) = id.split_once(':').filter(|(kind, _)| !matches!(*kind, "openalex" | "pubmed")) {
                args.push(SqlValue::Text(escape_like(bare)));
                let link = args.len();
                named.push_str(&format!(" OR url LIKE ?{link} ESCAPE '\\' OR pdf_url LIKE ?{link} ESCAPE '\\'"));
            }
            clause = format!("(({clause}) OR id IN (SELECT COALESCE(duplicate_of, id) FROM items WHERE {named}))");
        }
        wh.push(clause);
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
    // The last column holds the copies' source labels, separated by U+001F.
    let sql = format!(
        "SELECT {ITEM_COLS},
                (SELECT group_concat(d.source_label, char(31)) FROM items d WHERE d.duplicate_of = items.id)
         FROM items {tail}"
    );
    let mut st = c.prepare(&sql)?;
    let rows = st
        .query_map(params_from_iter(args), |r| Ok((item_from_row(r)?, r.get::<_, Option<String>>(27)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(it, labels)| {
            let mut also_on: Vec<String> = vec![];
            for l in labels.as_deref().unwrap_or_default().split('\u{1f}').filter(|l| !l.is_empty()) {
                if !also_on.iter().any(|x| x == l) {
                    also_on.push(l.to_string());
                }
            }
            row_from_item(it, also_on)
        })
        .collect())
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
        "SELECT {ITEM_COLS} FROM items WHERE topic_id = ?1 AND feedback = ?2 AND duplicate_of IS NULL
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

/// Records that the reader took the items matching `scope` (a WHERE clause over `items`) out of
/// their topic, so its scans don't bring them back: under every id its sources gave them (a
/// copy's "<id>@<kind>" is stored without the kind).
fn remember_removed(c: &Connection, scope: &str, params: impl rusqlite::Params) -> Result<()> {
    c.execute(
        &format!(
            "INSERT OR IGNORE INTO moved_out (topic_id, external_id, title_key)
             SELECT topic_id,
                    CASE WHEN external_id LIKE '%@' || source_kind
                         THEN substr(external_id, 1, length(external_id) - length(source_kind) - 1)
                         ELSE external_id END,
                    CASE WHEN title_key LIKE 'copy:%' OR title_key LIKE 'id:%' THEN '' ELSE title_key END
             FROM items WHERE {scope}"
        ),
        params,
    )?;
    Ok(())
}

/// Deletes items with the copies shown under them, and returns their documents. Their topic's
/// scans don't bring them back; adding one by hand does (see [`forget_moved`]).
pub fn delete(c: &Connection, ids: &[ItemId]) -> Result<Vec<String>> {
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let list = in_list(ids);
    let mut st = c.prepare(&format!("SELECT doc_path FROM items WHERE id IN ({list}) AND doc_path IS NOT NULL"))?;
    let docs = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    remember_removed(c, &format!("id IN ({list}) OR duplicate_of IN ({list})"), [])?;
    c.execute(&format!("DELETE FROM items WHERE id IN ({list})"), [])?;
    Ok(docs)
}

/// The items to run again (archived ones aside), in one topic or in all, oldest first: those
/// whose last triage or analysis failed, with the error they kept, and those found lately and
/// never scored in a place that scores what comes in (no error). An error of kind 2 (the item
/// can't be done) is left out. With `auto` (what a scan takes on by itself), so are the errors
/// that need the user first, and everything outside its limits.
pub fn unfinished(
    c: &Connection,
    topic_id: Option<TopicId>,
    auto: Option<AutoRetry>,
) -> Result<Vec<(ItemId, Option<String>)>> {
    let all = AutoRetry {
        triage: true,
        analysis: true,
        triage_tries: u32::MAX,
        analysis_tries: u32::MAX,
        since: 0,
        limit: u32::MAX,
    };
    let (kinds, a) = match auto {
        Some(a) => (1, a),
        None => (2, all),
    };
    // The work a scan would not run must not take up its places.
    let mut st = c.prepare(&format!(
        "SELECT id, error FROM items
         WHERE ({UNFINISHED})
           AND (error IS NULL
                OR (error_kind < ?2 AND error_tries < CASE WHEN error LIKE 'Analysis %' THEN ?4 ELSE ?3 END))
           AND CASE WHEN error LIKE 'Analysis %' THEN ?6 ELSE ?5 END
           AND fetched_at >= ?7
           AND duplicate_of IS NULL AND status != 'archived' AND (?1 IS NULL OR topic_id = ?1)
         ORDER BY id DESC LIMIT ?8"
    ))?;
    let mut rows = st
        .query_map(
            params![topic_id, kinds, a.triage_tries, a.analysis_tries, a.triage, a.analysis, a.since, a.limit],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?
        .collect::<rusqlite::Result<Vec<(ItemId, Option<String>)>>>()?;
    rows.sort_by_key(|(id, _)| *id);
    Ok(rows)
}

/// Whether the reader moved this item out of the topic or deleted it there (scans skip it).
pub fn was_removed(c: &Connection, topic_id: TopicId, n: &NewItem) -> Result<bool> {
    let ext = n.external_id.trim();
    Ok(c.query_row(
        "SELECT EXISTS (SELECT 1 FROM moved_out
                        WHERE topic_id = ?1 AND (external_id = ?2 OR (title_key != '' AND title_key = ?3)))",
        params![topic_id, ext, title_key(&n.title, ext)],
        |r| r.get(0),
    )?)
}

/// Lets a topic take an item (again) that was moved out of it or deleted before: the reader is adding it.
pub fn forget_moved(c: &Connection, topic_id: TopicId, n: &NewItem) -> Result<()> {
    let ext = n.external_id.trim();
    c.execute(
        "DELETE FROM moved_out WHERE topic_id = ?1 AND (external_id = ?2 OR title_key = ?3)",
        params![topic_id, ext, title_key(&n.title, ext)],
    )?;
    Ok(())
}

/// Moves items, with the copies shown under them, to another topic (or to My papers). An item
/// the destination already has (same id or title) stays where it is. Returns the items moved.
pub fn move_to(c: &mut Connection, ids: &[ItemId], dest: TopicId) -> Result<(Vec<ItemId>, u32)> {
    let tx = c.transaction()?;
    let (mut moved, mut already_there) = (vec![], 0);
    for id in ids {
        let primary: Option<(ItemId, TopicId)> = tx
            .query_row("SELECT COALESCE(duplicate_of, id), topic_id FROM items WHERE id = ?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?;
        let Some((primary, from)) = primary else { continue };
        if from == dest || moved.contains(&primary) {
            continue;
        }
        let taken: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM items d JOIN items m ON (m.id = ?1 OR m.duplicate_of = ?1)
                            WHERE d.topic_id = ?2 AND (d.external_id = m.external_id OR d.title_key = m.title_key))",
            params![primary, dest],
            |r| r.get(0),
        )?;
        if taken {
            already_there += 1;
            continue;
        }
        // The topic it leaves must not find it again with its next scan.
        remember_removed(&tx, "id = ?1 OR duplicate_of = ?1", [primary])?;
        tx.execute("UPDATE items SET topic_id = ?2 WHERE id = ?1 OR duplicate_of = ?1", params![primary, dest])?;
        // ...and the place it comes (back) to takes it.
        tx.execute(
            "DELETE FROM moved_out WHERE topic_id = ?2 AND (
                 external_id IN (SELECT external_id FROM items WHERE id = ?1 OR duplicate_of = ?1)
                 OR title_key IN (SELECT title_key FROM items WHERE id = ?1 OR duplicate_of = ?1))",
            params![primary, dest],
        )?;
        // What was waiting to be sent was chosen by the old topic's rules.
        tx.execute("DELETE FROM notify_queue WHERE item_id = ?1", [primary])?;
        moved.push(primary);
    }
    tx.commit()?;
    Ok((moved, already_there))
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

/// Whether a stored error is of the analysis (not the triage). See `jobs::JobKind::noun`.
pub fn is_analysis_error(error: &str) -> bool {
    error.starts_with("Analysis ")
}

/// Stores the item's triage and analysis with the scores they give. The work that succeeded
/// clears its error: a triage leaves a failed analysis standing (`after_triage`).
fn store_scores(c: &Connection, mut item: Item, after_triage: bool) -> Result<Item> {
    let keep_error = after_triage && item.error.as_deref().is_some_and(is_analysis_error);
    let (value, risk, relevance, priority) = derive_scores(item.triage.as_ref(), item.analysis.as_ref());
    item.value = value;
    item.risk = risk;
    item.relevance = relevance;
    item.priority = priority;
    c.execute(
        "UPDATE items SET triage_json = ?1, analysis_json = ?2, value = ?3, risk = ?4, relevance = ?5,
                          priority = ?6, analyzed_at = ?7, search_text = ?8,
                          error = CASE WHEN ?10 THEN error ELSE NULL END,
                          error_kind = CASE WHEN ?10 THEN error_kind ELSE 0 END,
                          error_tries = CASE WHEN ?10 THEN error_tries ELSE 0 END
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
            keep_error,
        ],
    )?;
    if !keep_error {
        item.error = None;
    }
    Ok(item)
}

pub fn save_triage(c: &Connection, id: ItemId, t: &Triage) -> Result<Item> {
    let mut item = require(c, id)?;
    item.triage = Some(t.clone());
    store_scores(c, item, true)
}

pub fn save_analysis(c: &Connection, id: ItemId, a: &Analysis, now: i64) -> Result<Item> {
    let mut item = require(c, id)?;
    item.analysis = Some(a.clone());
    item.analyzed_at = Some(now);
    store_scores(c, item, false)
}

/// Keeps why an item's triage or analysis failed. `kind`: 0 = may pass on a retry, 1 = needs
/// the user to fix a setting first, 2 = this item can't be done. Counts failures in a row.
pub fn set_error(c: &Connection, id: ItemId, error: &str, kind: u8) -> Result<()> {
    c.execute(
        "UPDATE items SET error = ?1, error_kind = ?3, error_tries = error_tries + 1 WHERE id = ?2",
        params![error, id, kind],
    )?;
    Ok(())
}

/// Gives an item a PDF link when it has none.
pub fn fill_pdf_url(c: &Connection, id: ItemId, url: &str) -> Result<()> {
    c.execute("UPDATE items SET pdf_url = ?1 WHERE id = ?2 AND (pdf_url IS NULL OR pdf_url = '')", params![url, id])?;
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
    fn finds_items_and_copies_by_external_id() {
        let (db, t) = setup();
        let t2 = db.with(|c| topics::insert(c, &Topic { name: "U".into(), ..Default::default() }, 1)).unwrap().id;
        let a = new_item("arxiv:2401.1", "A Study of Out-of-Order Cores");
        let mut copy = a.clone();
        copy.source_kind = "openalex".into();
        let ids = db.with(|c| insert_new(c, t, &[a.clone(), copy], 10)).unwrap();
        assert_eq!((ids.new.len(), ids.linked), (1, 1));
        let other = db.with(|c| insert_new(c, t2, &[new_item("arxiv:2401.12", "Another Topic Entirely Here")], 10));
        let other = other.unwrap().new[0];
        let ask = |ids: &[&str], topic| {
            let ids: Vec<String> = ids.iter().map(|s| s.to_string()).collect();
            db.with(|c| find_by_external_ids(c, &ids, topic)).unwrap()
        };
        let found = ask(&["arxiv:2401.1", "arxiv:2401.12", "doi:10.1/none", " "], None);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!((found[0].0.as_str(), found[0].1.item_id, found[0].1.topic_id), ("arxiv:2401.1", ids.new[0], t));
        assert_eq!((found[1].1.item_id, found[1].1.topic_id), (other, t2));
        assert!(ask(&["arxiv:2401.12"], Some(t)).is_empty());
        // Only the copy matches: it resolves to its primary.
        db.with(|c| c.execute("UPDATE items SET external_id = 'x' WHERE id = ?1", [ids.new[0]]).map_err(Into::into))
            .unwrap();
        assert_eq!(ask(&["arxiv:2401.1"], Some(t))[0].1.item_id, ids.new[0]);

        let mut retitled = a.clone();
        retitled.external_id = "doi:10.9/elsewhere".into();
        assert_eq!(db.with(|c| primary_of(c, t, &retitled)).unwrap(), Some(ids.new[0]));
        retitled.title = "Nothing like it at all, really".into();
        assert_eq!(db.with(|c| primary_of(c, t, &retitled)).unwrap(), None);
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
        // same source and title: skipped as before
        assert_eq!((ids.new.len(), ids.linked), (2, 0));
        let again = db.with(|c| insert_new(c, t, &[a], 11)).unwrap();
        assert_eq!(again, Inserted::default());
    }

    fn from(kind: &str, label: &str, id: &str, title: &str, url: &str) -> NewItem {
        NewItem {
            external_id: id.into(),
            source_kind: kind.into(),
            source_label: label.into(),
            title: title.into(),
            url: url.into(),
            published: Some("2026-03-01".into()),
            ..Default::default()
        }
    }

    const PAPER: &str = "Scaling Laws for Sparse Mixture-of-Experts Accelerators";

    #[test]
    fn links_copies_across_sources() {
        let (db, t) = setup();
        let mut story =
            from("hackernews", "Hacker News", "hn:7", "Sparse MoE chips scale", "https://arxiv.org/abs/2403.01234v2");
        story.abstract_text = "12 points · 3 comments · Discussion: https://news.ycombinator.com/item?id=7".into();
        let batch = vec![
            story,
            from("arxiv", "arXiv", "arxiv:2403.01234", PAPER, "https://arxiv.org/abs/2403.01234"),
            from(
                "semantic_scholar",
                "Semantic Scholar",
                "arxiv:2403.01234",
                PAPER,
                "https://www.semanticscholar.org/p/1",
            ),
            from("google_news", "The Register", "gnews:1", PAPER, "https://news.google.com/a/1"),
            // same title, but a different arXiv id: another paper
            from("openalex", "OpenAlex", "arxiv:2401.99999", PAPER, "https://arxiv.org/abs/2401.99999"),
        ];
        let ins = db.with(|c| insert_new(c, t, &batch, 10)).unwrap();
        assert_eq!((ins.new.len(), ins.linked), (2, 3));
        let primary = ins.new[0];
        assert_eq!(db.with(|c| require(c, primary)).unwrap().source_kind, "arxiv"); // the paper, though listed second
        assert_eq!(db.with(|c| require(c, ins.new[1])).unwrap().external_id, "arxiv:2401.99999");
        assert_eq!(db.with(|c| insert_new(c, t, &batch, 11)).unwrap(), Inserted::default());

        let item = db.with(|c| require(c, primary)).unwrap();
        let labels: Vec<&str> = item.also_on.iter().map(|c| c.source_label.as_str()).collect();
        assert_eq!(labels, vec!["Semantic Scholar", "Hacker News", "The Register"]);
        let hn = &item.also_on[1];
        assert_eq!(hn.url, "https://news.ycombinator.com/item?id=7");
        assert_eq!(hn.note, "12 points · 3 comments");
        let copy = db.with(|c| require(c, hn.id)).unwrap();
        assert_eq!(copy.duplicate_of, Some(primary));
        let s2 = db.with(|c| require(c, item.also_on[0].id)).unwrap();
        assert_eq!(s2.external_id, "arxiv:2403.01234@semantic_scholar");

        // only primaries are listed and counted
        let rows = db.with(|c| list(c, &ItemFilter::default())).unwrap();
        assert_eq!(rows.len(), 2);
        let row = rows.iter().find(|r| r.id == primary).unwrap();
        assert_eq!(row.also_on, vec!["Semantic Scholar", "Hacker News", "The Register"]);
        assert!(rows.iter().find(|r| r.id != primary).unwrap().also_on.is_empty());
        assert_eq!(db.with(|c| topics::stats(c)).unwrap()[0].total, 2);

        // deleting the primary deletes its copies
        db.with(|c| delete(c, &[primary])).unwrap();
        assert!(db.with(|c| get(c, hn.id)).unwrap().is_none());
    }

    #[test]
    fn first_item_stays_primary_across_scans() {
        let (db, t) = setup();
        let link = from("reddit", "r/hardware", "reddit:t3_1", "Neat result", "https://www.reddit.com/r/hardware/1/");
        let link = NewItem { abstract_text: "Link: https://arxiv.org/abs/2403.01234".into(), ..link };
        let first = db.with(|c| insert_new(c, t, &[link], 1)).unwrap();
        let paper = from("arxiv", "arXiv", "arxiv:2403.01234v2", PAPER, "https://arxiv.org/abs/2403.01234v2");
        let later = db.with(|c| insert_new(c, t, &[paper], 2)).unwrap();
        // the paper is linked, not queued for triage
        assert_eq!((later.new.len(), later.linked), (0, 1));
        let rows = db.with(|c| list(c, &ItemFilter::default())).unwrap();
        assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), first.new);
        assert_eq!(rows[0].also_on, vec!["arXiv"]);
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
            .unwrap()
            .new;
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
    fn a_later_scan_fills_in_a_missing_pdf_link() {
        let (db, t) = setup();
        let id =
            db.with(|c| insert_new(c, t, &[new_item("rss:1", "A report that had no PDF link")], 1)).unwrap().new[0];
        let mut again = new_item("rss:1", "A report that had no PDF link");
        again.pdf_url = Some("https://example.org/1.pdf".into());
        let res = db.with(|c| insert_new(c, t, &[again.clone()], 2)).unwrap();
        assert_eq!((res.new.len(), res.linked), (0, 0));
        assert_eq!(db.with(|c| require(c, id)).unwrap().pdf_url.as_deref(), Some("https://example.org/1.pdf"));
        // A link it has is kept.
        again.pdf_url = Some("https://example.org/other.pdf".into());
        db.with(|c| insert_new(c, t, &[again], 3)).unwrap();
        assert_eq!(db.with(|c| require(c, id)).unwrap().pdf_url.as_deref(), Some("https://example.org/1.pdf"));
    }

    #[test]
    fn search_finds_a_paper_by_its_id_or_link() {
        let (db, t) = setup();
        let mut by_link = new_item("openalex:W77", "Speculative execution in small cores");
        by_link.url = "https://doi.org/10.1145/ABC.123".into();
        by_link.pdf_url = Some("https://example.org/w7/paper.pdf".into());
        let mut copy = new_item("arxiv:2401.01234", "A story about sparse attention models");
        copy.source_kind = "hackernews".into();
        let ids = db
            .with(|c| {
                let first = insert_new(c, t, &[new_item("x", "A story about sparse attention models"), by_link], 100)?;
                insert_new(c, t, &[copy], 101).map(|second| (first.new, second.linked))
            })
            .unwrap();
        assert_eq!((ids.0.len(), ids.1), (2, 1));
        let found = |q: &str| {
            let f = ItemFilter { search: Some(q.into()), ..Default::default() };
            db.with(|c| list(c, &f)).unwrap().into_iter().map(|r| r.id).collect::<Vec<_>>()
        };
        // The copy's id finds the item it is shown under.
        assert_eq!(found("arXiv:2401.01234v2"), vec![ids.0[0]]);
        assert_eq!(found("https://arxiv.org/abs/2401.01234"), vec![ids.0[0]]);
        assert_eq!(found("10.1145/abc.123"), vec![ids.0[1]]);
        assert_eq!(found("https://doi.org/10.1145/ABC.123"), vec![ids.0[1]]);
        assert_eq!(found("https://dl.acm.org/doi/full/10.1145/abc.123?af=R"), vec![ids.0[1]]);
        assert_eq!(found("W77"), vec![ids.0[1]]);
        assert!(found("10.1145/none").is_empty());
        // A short OpenAlex id is not looked for inside links.
        assert!(found("W7").is_empty());
        // Words still search as before.
        assert_eq!(found("sparse attention"), vec![ids.0[0]]);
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
            .unwrap()
            .new;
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
        let ids = db.with(|c| insert_new(c, t, &many, 1)).unwrap().new;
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
        let down = db.with(|c| insert_new(c, t, &[new_item("d", "Disliked thing about finance")], 1)).unwrap().new;
        db.with(|c| set_feedback(c, &down, Some(Feedback::Down), 50)).unwrap();
        let foreign =
            db.with(|c| insert_new(c, other, &[new_item("f", "Other topic's favourite item")], 1)).unwrap().new;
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
