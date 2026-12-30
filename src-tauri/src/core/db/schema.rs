//! Schema migrations, tracked with `PRAGMA user_version`.

use anyhow::Result;
use rusqlite::Connection;

const MIGRATIONS: &[&str] = &[
    // 1: initial schema
    r#"
    CREATE TABLE topics (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        json        TEXT NOT NULL,
        created_at  INTEGER NOT NULL,
        last_scan   INTEGER
    );

    CREATE TABLE items (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        topic_id      INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
        external_id   TEXT NOT NULL,
        title_key     TEXT NOT NULL,
        source_kind   TEXT NOT NULL DEFAULT '',
        source_label  TEXT NOT NULL DEFAULT '',
        title         TEXT NOT NULL DEFAULT '',
        authors       TEXT NOT NULL DEFAULT '',
        abstract      TEXT NOT NULL DEFAULT '',
        venue         TEXT NOT NULL DEFAULT '',
        url           TEXT NOT NULL DEFAULT '',
        pdf_url       TEXT,
        published     TEXT,
        fetched_at    INTEGER NOT NULL,
        doc_path      TEXT,
        status        TEXT NOT NULL DEFAULT 'new',
        starred       INTEGER NOT NULL DEFAULT 0,
        triage_json   TEXT,
        analysis_json TEXT,
        value         INTEGER,
        risk          INTEGER,
        relevance     INTEGER,
        priority      TEXT,
        analyzed_at   INTEGER,
        error         TEXT,
        search_text   TEXT NOT NULL DEFAULT '',
        UNIQUE(topic_id, external_id),
        UNIQUE(topic_id, title_key)
    );
    CREATE INDEX items_topic_status ON items(topic_id, status);
    CREATE INDEX items_published ON items(published);
    CREATE INDEX items_fetched ON items(fetched_at);
    CREATE INDEX items_value ON items(value);

    CREATE TABLE channels (
        id        TEXT PRIMARY KEY,
        json      TEXT NOT NULL,
        position  INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE providers (
        id        TEXT PRIMARY KEY,
        json      TEXT NOT NULL,
        position  INTEGER NOT NULL DEFAULT 0
    );

    CREATE TABLE settings (
        id    INTEGER PRIMARY KEY CHECK (id = 1),
        json  TEXT NOT NULL
    );

    CREATE TABLE usage (
        id             INTEGER PRIMARY KEY AUTOINCREMENT,
        ts             INTEGER NOT NULL,
        topic_id       INTEGER,
        provider       TEXT NOT NULL,
        model          TEXT NOT NULL,
        kind           TEXT NOT NULL,
        input_tokens   INTEGER NOT NULL,
        output_tokens  INTEGER NOT NULL,
        cost           REAL NOT NULL
    );
    CREATE INDEX usage_ts ON usage(ts);

    CREATE TABLE logs (
        id        INTEGER PRIMARY KEY AUTOINCREMENT,
        ts        INTEGER NOT NULL,
        level     TEXT NOT NULL,
        topic_id  INTEGER,
        message   TEXT NOT NULL
    );

    CREATE TABLE notify_queue (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        topic_id    INTEGER NOT NULL,
        channel_id  TEXT NOT NULL,
        item_id     INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        reason      TEXT NOT NULL,
        queued_at   INTEGER NOT NULL,
        UNIQUE(channel_id, item_id)
    );

    CREATE TABLE notify_sent (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        ts          INTEGER NOT NULL,
        channel_id  TEXT NOT NULL
    );
    CREATE INDEX notify_sent_ts ON notify_sent(ts);

    CREATE TABLE notified_items (
        channel_id  TEXT NOT NULL,
        item_id     INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        ts          INTEGER NOT NULL,
        PRIMARY KEY (channel_id, item_id)
    );

    CREATE TABLE meta (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );

    CREATE TABLE secret_index (
        key  TEXT PRIMARY KEY
    );

    -- Fallback store used only when the OS keychain is unavailable.
    CREATE TABLE secrets (
        key    TEXT PRIMARY KEY,
        value  TEXT NOT NULL
    );
    "#,
    // 2: reader feedback on items ('up' | 'down'), with when it was given
    r#"
    ALTER TABLE items ADD COLUMN feedback TEXT;
    ALTER TABLE items ADD COLUMN feedback_at INTEGER;
    CREATE INDEX items_topic_feedback ON items(topic_id, feedback, feedback_at);
    "#,
    // 3: the same work or story from several sources: copies point to the item shown (the primary)
    r#"
    ALTER TABLE items ADD COLUMN duplicate_of INTEGER REFERENCES items(id) ON DELETE CASCADE;
    CREATE INDEX items_duplicate_of ON items(duplicate_of);
    "#,
    // 4: questions and answers about one item ("Ask about this")
    r#"
    CREATE TABLE item_chat (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        item_id     INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        role        TEXT NOT NULL,
        content     TEXT NOT NULL,
        based_on    TEXT,
        created_at  INTEGER NOT NULL
    );
    CREATE INDEX item_chat_item ON item_chat(item_id, id);
    "#,
    // 5: the latest digest briefing of each topic, until the reader dismisses it
    r#"
    CREATE TABLE briefings (
        topic_id    INTEGER PRIMARY KEY REFERENCES topics(id) ON DELETE CASCADE,
        text        TEXT NOT NULL,
        item_count  INTEGER NOT NULL,
        created_at  INTEGER NOT NULL
    );
    "#,
    // 6: items sent to Zotero, with the key of the Zotero item they became
    r#"
    CREATE TABLE zotero_items (
        item_id   INTEGER PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
        user_id   INTEGER NOT NULL,
        item_key  TEXT NOT NULL,
        sent_at   INTEGER NOT NULL
    );
    "#,
    // 7: papers seen in citation graphs, per topic, with their triage (they are not items)
    r#"
    CREATE TABLE paper_cache (
        work_id      TEXT NOT NULL,
        topic_id     INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
        json         TEXT NOT NULL,
        triage_json  TEXT,
        fetched_at   INTEGER NOT NULL,
        scored_at    INTEGER,
        PRIMARY KEY (topic_id, work_id)
    );
    "#,
    // 8: triage of papers in relation to the paper a citation graph starts from (no topic involved)
    r#"
    CREATE TABLE paper_relation (
        seed_id      TEXT NOT NULL,
        work_id      TEXT NOT NULL,
        triage_json  TEXT NOT NULL,
        scored_at    INTEGER NOT NULL,
        PRIMARY KEY (seed_id, work_id)
    );
    "#,
    // 9: what kind of failure an item's error is (0 = may pass on a retry, 1 = needs the user to
    //    fix a setting first, 2 = this item can't be done), how many times it failed in a row,
    //    and the items moved out of a topic
    r#"
    ALTER TABLE items ADD COLUMN error_kind INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE items ADD COLUMN error_tries INTEGER NOT NULL DEFAULT 0;

    -- Items the reader moved out of a topic: its scans don't bring them back.
    CREATE TABLE moved_out (
        topic_id     INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
        external_id  TEXT NOT NULL,
        title_key    TEXT NOT NULL DEFAULT '',
        PRIMARY KEY (topic_id, external_id)
    );
    "#,
    // 10: highlights and notes on an item's document; what a question was about (the passage
    //     the reader selected) and what an answer was given from the network
    r#"
    CREATE TABLE annotations (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        item_id     INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        kind        TEXT NOT NULL,               -- 'highlight' | 'note'
        color       TEXT NOT NULL DEFAULT 'yellow',
        page        INTEGER,                     -- 1-based; NULL for a note on the item as a whole
        quote       TEXT NOT NULL DEFAULT '',    -- the highlighted text
        prefix      TEXT NOT NULL DEFAULT '',    -- the text just before and after it, to find
        suffix      TEXT NOT NULL DEFAULT '',    --   the passage again in another copy of the file
        rects_json  TEXT NOT NULL DEFAULT '[]',  -- [[x, y, w, h], ...] as fractions of the page
        comment     TEXT NOT NULL DEFAULT '',
        search_text TEXT NOT NULL DEFAULT '',    -- quote and comment in lower case, for the inbox search
        chat_id     INTEGER REFERENCES item_chat(id) ON DELETE SET NULL,
        created_at  INTEGER NOT NULL,
        updated_at  INTEGER NOT NULL
    );
    CREATE INDEX annotations_item ON annotations(item_id, page);

    ALTER TABLE item_chat ADD COLUMN context_json TEXT;
    ALTER TABLE item_chat ADD COLUMN sources_json TEXT;
    "#,
    // 11: marks the assistant makes on a document when asked to, and other ways to draw one
    //     than colour over the text; what an answer did on the document
    r#"
    ALTER TABLE annotations ADD COLUMN style TEXT NOT NULL DEFAULT 'fill';      -- 'fill' | 'underline' | 'box'
    ALTER TABLE annotations ADD COLUMN author TEXT NOT NULL DEFAULT 'reader';   -- 'reader' | 'assistant'
    ALTER TABLE item_chat ADD COLUMN actions_json TEXT;
    "#,
    // 12: drawings made by hand on a page (kind 'drawing'), more ways to draw a mark ('strike',
    //     'circle', 'arrow'), and the text Scout reads from the pages of a scan
    r#"
    ALTER TABLE annotations ADD COLUMN strokes_json TEXT NOT NULL DEFAULT '[]';  -- [[x, y, x, y, ...], ...]

    CREATE TABLE page_text (
        item_id     INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE,
        page        INTEGER NOT NULL,            -- 1-based
        lines_json  TEXT NOT NULL,               -- [[{text, x, y, w, h}, ...], ...] as fractions of the page
        created_at  INTEGER NOT NULL,
        PRIMARY KEY (item_id, page)
    );
    "#,
    // 13: diagrams the assistant draws on a page (kind 'diagram')
    r#"
    ALTER TABLE annotations ADD COLUMN shapes_json TEXT NOT NULL DEFAULT '[]';  -- [{kind, x, y, w, h, points, text, ...}, ...]
    "#,
];

/// The `PRAGMA user_version` of a database this build has brought up to date.
pub fn latest() -> i64 {
    MIGRATIONS.len() as i64
}

pub fn migrate(conn: &mut Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate() {
        let version = i as i64 + 1;
        if version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_made_before_the_assistant_could_are_the_readers() {
        // A database as 0.7.0-beta.1 left it, with a highlight and an answer in it.
        let mut conn = Connection::open_in_memory().unwrap();
        for sql in &MIGRATIONS[..10] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 10).unwrap();
        conn.execute_batch(
            "INSERT INTO topics (json, created_at) VALUES ('{}', 1);
             INSERT INTO items (topic_id, external_id, title_key, source_kind, title, fetched_at)
             VALUES (1, 'doi:10.1/x', 'a paper', 'crossref', 'A paper', 1);
             INSERT INTO item_chat (item_id, role, content, created_at) VALUES (1, 'assistant', 'An answer.', 1);
             INSERT INTO annotations (item_id, kind, page, quote, rects_json, created_at, updated_at)
             VALUES (1, 'highlight', 2, 'a passage', '[[0.1,0.1,0.5,0.02]]', 1, 1);",
        )
        .unwrap();

        migrate(&mut conn).unwrap();
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(version, latest());
        let (style, author): (String, String) =
            conn.query_row("SELECT style, author FROM annotations", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((style.as_str(), author.as_str()), ("fill", "reader"));
        let actions: Option<String> = conn.query_row("SELECT actions_json FROM item_chat", [], |r| r.get(0)).unwrap();
        assert_eq!(actions, None);
        // And none of them is a drawing.
        let strokes: String = conn.query_row("SELECT strokes_json FROM annotations", [], |r| r.get(0)).unwrap();
        assert_eq!(strokes, "[]");
        let read: i64 = conn.query_row("SELECT count(*) FROM page_text", [], |r| r.get(0)).unwrap();
        assert_eq!(read, 0);
    }
}
