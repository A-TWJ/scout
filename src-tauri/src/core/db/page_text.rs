//! The text Scout read from the pages of a scanned document, kept with the item.

use anyhow::Result;
use rusqlite::{params, Connection};

use crate::models::{ItemId, PageText, PageWord};

/// Keeps (or replaces) what was read on one page.
pub fn save(c: &Connection, item: ItemId, page: &PageText, now: i64) -> Result<()> {
    c.execute(
        "INSERT INTO page_text (item_id, page, lines_json, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(item_id, page) DO UPDATE SET lines_json = excluded.lines_json, created_at = excluded.created_at",
        params![item, page.page, serde_json::to_string(&page.lines)?, now],
    )?;
    Ok(())
}

/// The pages read so far, in order.
pub fn list(c: &Connection, item: ItemId) -> Result<Vec<PageText>> {
    let mut st = c.prepare("SELECT page, lines_json FROM page_text WHERE item_id = ?1 ORDER BY page")?;
    let rows = st.query_map([item], |r| Ok((r.get::<_, u32>(0)?, r.get::<_, String>(1)?)))?;
    let mut out = vec![];
    for row in rows {
        let (page, lines) = row?;
        out.push(PageText { page, lines: serde_json::from_str(&lines).unwrap_or_default() });
    }
    Ok(out)
}

/// The same as plain text, a string for every page up to the last one read (empty for a page
/// in between that was not). Empty when nothing was read.
pub fn plain(c: &Connection, item: ItemId) -> Result<Vec<String>> {
    let pages = list(c, item)?;
    let last = pages.iter().map(|p| p.page).max().unwrap_or(0) as usize;
    let mut out = vec![String::new(); last];
    let line = |words: &Vec<PageWord>| words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ");
    for p in pages.iter().filter(|p| p.page > 0) {
        out[p.page as usize - 1] = p.lines.iter().map(line).collect::<Vec<_>>().join("\n");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::db::{items, topics, Db};
    use crate::models::{NewItem, Topic};

    #[test]
    fn what_was_read_on_a_page_is_kept_with_the_item() {
        let db = Db::open_in_memory().unwrap();
        let item = db
            .with(|c| {
                let t = topics::insert(c, &Topic { name: "T".into(), ..Default::default() }, 1)?;
                let new = NewItem { external_id: "file:1".into(), title: "A scan".into(), ..Default::default() };
                Ok(items::insert_new(c, t.id, &[new], 1)?.new[0])
            })
            .unwrap();
        let word = |text: &str, x: f64| PageWord { text: text.into(), x, y: 0.1, w: 0.1, h: 0.02 };
        let third =
            PageText { page: 3, lines: vec![vec![word("Third", 0.1), word("page", 0.25)], vec![word("ends.", 0.1)]] };
        db.with(|c| save(c, item, &third, 1)).unwrap();
        db.with(|c| save(c, item, &PageText { page: 1, lines: vec![vec![word("Frist", 0.1)]] }, 1)).unwrap();
        // Read again: the page is replaced.
        db.with(|c| save(c, item, &PageText { page: 1, lines: vec![vec![word("First", 0.1)]] }, 2)).unwrap();

        let pages = db.with(|c| list(c, item)).unwrap();
        assert_eq!(pages.iter().map(|p| p.page).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(pages[1], third);
        assert_eq!(db.with(|c| plain(c, item)).unwrap(), ["First", "", "Third page\nends."]);
        assert!(db.with(|c| plain(c, item + 1)).unwrap().is_empty());

        db.with(|c| items::delete(c, &[item])).unwrap();
        assert!(db.with(|c| list(c, item)).unwrap().is_empty());
    }
}
