//! Highlights, notes and drawings on an item's document: the reader's, and the assistant's.

use std::collections::HashMap;

use anyhow::{anyhow, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{Annotation, ItemId, NoteHit};

const COLS: &str = "id, item_id, kind, color, page, quote, prefix, suffix, rects_json, comment, chat_id, created_at, \
                    updated_at, style, author, strokes_json, shapes_json";

/// Longest quote and comment kept, in characters. A selection across many pages is cut.
pub const MAX_QUOTE_CHARS: usize = 8_000;
pub const MAX_COMMENT_CHARS: usize = 20_000;
/// Rectangles kept for one highlight (one per line of text, roughly).
const MAX_RECTS: usize = 400;
/// Lines kept of one drawing, and numbers of one line (two for each point).
const MAX_STROKES: usize = 300;
const MAX_STROKE_NUMBERS: usize = 4000;
/// What one diagram may be made of.
const MAX_SHAPES: usize = 200;
const MAX_SHAPE_NUMBERS: usize = 800;
const MAX_SHAPE_CHARS: usize = 200;
const SHAPES: [&str; 11] =
    ["box", "round", "ellipse", "diamond", "cylinder", "note", "text", "line", "label", "stroke", "title"];

fn from_row(r: &Row) -> rusqlite::Result<Annotation> {
    let rects: String = r.get(8)?;
    let strokes: String = r.get(15)?;
    let shapes: String = r.get(16)?;
    Ok(Annotation {
        strokes: serde_json::from_str(&strokes).unwrap_or_default(),
        shapes: serde_json::from_str(&shapes).unwrap_or_default(),
        id: r.get(0)?,
        item_id: r.get(1)?,
        kind: r.get(2)?,
        color: r.get(3)?,
        page: r.get(4)?,
        quote: r.get(5)?,
        prefix: r.get(6)?,
        suffix: r.get(7)?,
        rects: serde_json::from_str(&rects).unwrap_or_default(),
        comment: r.get(9)?,
        chat_id: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
        style: r.get(13)?,
        author: r.get(14)?,
    })
}

/// What the inbox search reads of one. Lower case is made here: SQLite's own only knows ASCII.
fn search_text(a: &Annotation) -> String {
    format!("{}\n{}", a.quote, a.comment).to_lowercase()
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// What may be stored: a known kind and colour, a positive page, rectangles inside the page.
fn clean(mut a: Annotation) -> Result<Annotation> {
    a.kind = match a.kind.as_str() {
        "highlight" | "note" | "drawing" | "diagram" => a.kind,
        _ => return Err(anyhow!("Unknown kind of annotation.")),
    };
    if !matches!(a.color.as_str(), "yellow" | "green" | "blue" | "pink" | "purple") {
        a.color = "yellow".into();
    }
    if !matches!(a.style.as_str(), "fill" | "underline" | "strike" | "box" | "circle" | "arrow") {
        a.style = "fill".into();
    }
    if a.author != "assistant" {
        a.author = "reader".into();
    }
    a.page = a.page.filter(|p| *p > 0);
    a.quote = clip(&a.quote, MAX_QUOTE_CHARS);
    a.prefix = clip(&a.prefix, 200);
    a.suffix = clip(&a.suffix, 200);
    a.comment = clip(&a.comment, MAX_COMMENT_CHARS);
    a.rects.retain(|r| r.iter().all(|v| v.is_finite() && (-0.01..=1.01).contains(v)) && r[2] > 0.0 && r[3] > 0.0);
    a.rects.truncate(MAX_RECTS);
    if a.kind == "drawing" {
        let on_page = |s: &Vec<f64>| s.iter().all(|v| v.is_finite() && (-0.01..=1.01).contains(v));
        a.strokes.retain(|s| s.len() >= 4 && s.len() % 2 == 0 && s.len() <= MAX_STROKE_NUMBERS && on_page(s));
        a.strokes.truncate(MAX_STROKES);
        if a.page.is_none() || a.strokes.is_empty() {
            return Err(anyhow!("A drawing needs its lines on a page."));
        }
        // Its place is the box around its lines, whatever was sent.
        let points = || a.strokes.iter().flat_map(|s| s.chunks(2));
        let low = |i: usize| points().map(|p| p[i]).fold(f64::INFINITY, f64::min).max(0.0);
        let high = |i: usize| points().map(|p| p[i]).fold(f64::NEG_INFINITY, f64::max).min(1.0);
        let (x, y) = (low(0), low(1));
        a.rects = vec![[x, y, (high(0) - x).max(0.004), (high(1) - y).max(0.004)]];
        a.style = "fill".into();
    } else {
        a.strokes.clear();
    }
    if a.kind == "diagram" {
        let on_page = |v: &f64| v.is_finite() && (-0.01..=1.01).contains(v);
        a.shapes.retain(|s| {
            SHAPES.contains(&s.kind.as_str())
                && [s.x, s.y, s.w, s.h, s.size].iter().all(on_page)
                && s.points.len() <= MAX_SHAPE_NUMBERS
                && s.points.len() % 2 == 0
                && s.points.iter().all(on_page)
        });
        a.shapes.truncate(MAX_SHAPES);
        for s in &mut a.shapes {
            s.text = s.text.chars().take(MAX_SHAPE_CHARS).collect();
            if !matches!(s.color.as_str(), "yellow" | "green" | "blue" | "pink" | "purple") {
                s.color.clear();
            }
        }
        if a.page.is_none() || a.shapes.is_empty() {
            return Err(anyhow!("A diagram needs its blocks on a page."));
        }
        // Its place is the box around everything it is made of, whatever was sent.
        // A connector and a line by hand are where their points are; anything else is a box.
        let ends = |s: &crate::models::Shape, at: f64, long: f64, skip: usize| -> Vec<f64> {
            if s.points.is_empty() {
                vec![at, at + long]
            } else {
                s.points.iter().copied().skip(skip).step_by(2).collect()
            }
        };
        let xs = || a.shapes.iter().flat_map(|s| ends(s, s.x, s.w, 0));
        let ys = || a.shapes.iter().flat_map(|s| ends(s, s.y, s.h, 1));
        let (x, y) = (xs().fold(f64::INFINITY, f64::min).max(0.0), ys().fold(f64::INFINITY, f64::min).max(0.0));
        let (right, bottom) = (xs().fold(0.0, f64::max).min(1.0), ys().fold(0.0, f64::max).min(1.0));
        a.rects = vec![[x, y, (right - x).max(0.004), (bottom - y).max(0.004)]];
        a.style = "fill".into();
    } else {
        a.shapes.clear();
    }
    if a.kind == "highlight" && (a.page.is_none() || a.rects.is_empty()) {
        return Err(anyhow!("A highlight needs its place on a page."));
    }
    if a.kind == "note" && a.comment.is_empty() && a.quote.is_empty() {
        return Err(anyhow!("Write the note first."));
    }
    Ok(a)
}

/// An item's highlights and notes, in reading order: by page, then from the top of the page.
/// Notes on the item as a whole (no page) come first.
pub fn list(c: &Connection, item_id: ItemId) -> Result<Vec<Annotation>> {
    let mut st = c.prepare(&format!("SELECT {COLS} FROM annotations WHERE item_id = ?1"))?;
    let mut rows = st.query_map([item_id], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    let top = |a: &Annotation| a.rects.iter().map(|r| r[1]).fold(f64::INFINITY, f64::min);
    rows.sort_by(|a, b| {
        (a.page.unwrap_or(0), top(a))
            .partial_cmp(&(b.page.unwrap_or(0), top(b)))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.id.cmp(&b.id))
    });
    Ok(rows)
}

/// The same for several items at once (an export), by item.
pub fn for_items(c: &Connection, ids: &[ItemId]) -> Result<HashMap<ItemId, Vec<Annotation>>> {
    let mut out = HashMap::new();
    for id in ids {
        let list = list(c, *id)?;
        if !list.is_empty() {
            out.insert(*id, list);
        }
    }
    Ok(out)
}

/// The highlights and notes, on any item, that have every word of `query` in what they quote
/// or say: those changed last first.
pub fn search(c: &Connection, query: &str, limit: usize) -> Result<Vec<NoteHit>> {
    let mut args: Vec<rusqlite::types::Value> =
        query.split_whitespace().map(|w| super::items::escape_like(&w.to_lowercase()).into()).collect();
    if args.is_empty() {
        return Ok(vec![]);
    }
    let cols = COLS.split(", ").map(|col| format!("a.{}", col.trim())).collect::<Vec<_>>().join(", ");
    let words =
        (1..=args.len()).map(|n| format!("a.search_text LIKE ?{n} ESCAPE '\\'")).collect::<Vec<_>>().join(" AND ");
    args.push((limit as i64).into());
    let mut st = c.prepare(&format!(
        "SELECT {cols}, i.title, i.topic_id FROM annotations a JOIN items i ON i.id = a.item_id \
         WHERE {words} ORDER BY a.updated_at DESC, a.id DESC LIMIT ?{}",
        args.len()
    ))?;
    let rows = st.query_map(rusqlite::params_from_iter(args), |r| {
        Ok(NoteHit { annotation: from_row(r)?, title: r.get(17)?, topic_id: r.get(18)? })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn get(c: &Connection, id: i64) -> Result<Option<Annotation>> {
    Ok(c.query_row(&format!("SELECT {COLS} FROM annotations WHERE id = ?1"), [id], from_row).optional()?)
}

/// Adds an annotation (id 0), or changes the colour, the way it is drawn and the comment of one
/// that exists: where a highlight is, what it quotes and who made it never change. A drawing
/// that exists can also get more lines, or lose some, and a diagram can be moved on its page.
pub fn save(c: &Connection, a: Annotation, now: i64) -> Result<Annotation> {
    if a.id != 0 {
        let old = get(c, a.id)?.ok_or_else(|| anyhow!("That highlight or note is gone."))?;
        let strokes = if old.kind == "drawing" { a.strokes } else { vec![] };
        // A diagram keeps what it is made of unless it comes back whole, somewhere else on the page.
        let moved = old.kind == "diagram" && a.shapes.len() == old.shapes.len();
        let shapes = if moved { a.shapes } else { old.shapes.clone() };
        let a = clean(Annotation { color: a.color, style: a.style, comment: a.comment, strokes, shapes, ..old })?;
        c.execute(
            "UPDATE annotations SET color = ?2, comment = ?3, search_text = ?4, updated_at = ?5, style = ?6,
                                    strokes_json = ?7, rects_json = ?8, shapes_json = ?9
             WHERE id = ?1",
            params![
                a.id,
                a.color,
                a.comment,
                search_text(&a),
                now,
                a.style,
                serde_json::to_string(&a.strokes)?,
                serde_json::to_string(&a.rects)?,
                serde_json::to_string(&a.shapes)?
            ],
        )?;
        return Ok(Annotation { updated_at: now, ..a });
    }
    let mut a = clean(a)?;
    // The answer a note was saved from may be gone by now (a cleared conversation, and the
    // note put back by an undo): the note stands without it.
    if let Some(chat) = a.chat_id {
        let kept: Option<i64> =
            c.query_row("SELECT id FROM item_chat WHERE id = ?1", [chat], |r| r.get(0)).optional()?;
        a.chat_id = kept;
    }
    c.execute(
        "INSERT INTO annotations (item_id, kind, color, page, quote, prefix, suffix, rects_json, comment, chat_id,
                                  created_at, updated_at, search_text, style, author, strokes_json, shapes_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            a.item_id,
            a.kind,
            a.color,
            a.page,
            a.quote,
            a.prefix,
            a.suffix,
            serde_json::to_string(&a.rects)?,
            a.comment,
            a.chat_id,
            now,
            search_text(&a),
            a.style,
            a.author,
            serde_json::to_string(&a.strokes)?,
            serde_json::to_string(&a.shapes)?
        ],
    )?;
    Ok(Annotation { id: c.last_insert_rowid(), created_at: now, updated_at: now, ..a })
}

/// Deletes one; returns the item it was on.
pub fn delete(c: &Connection, id: i64) -> Result<Option<ItemId>> {
    let item: Option<ItemId> =
        c.query_row("SELECT item_id FROM annotations WHERE id = ?1", [id], |r| r.get(0)).optional()?;
    c.execute("DELETE FROM annotations WHERE id = ?1", [id])?;
    Ok(item)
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
                    external_id: "doi:10.1/x".into(),
                    title: "A paper to read closely".into(),
                    ..Default::default()
                };
                Ok(items::insert_new(c, t.id, &[item], 1)?.new[0])
            })
            .unwrap();
        (db, id)
    }

    fn highlight(item_id: ItemId, page: u32, y: f64, quote: &str) -> Annotation {
        Annotation {
            item_id,
            kind: "highlight".into(),
            color: "green".into(),
            page: Some(page),
            quote: quote.into(),
            rects: vec![[0.1, y, 0.5, 0.02]],
            ..Default::default()
        }
    }

    #[test]
    fn highlights_and_notes_round_trip_in_reading_order() {
        let (db, item) = setup();
        let save = |a: Annotation| db.with(|c| save(c, a, 100)).unwrap();
        let late = save(highlight(item, 3, 0.2, "on page three"));
        let low = save(highlight(item, 1, 0.8, "low on page one"));
        let high = save(highlight(item, 1, 0.1, "high on page one"));
        let note = save(Annotation {
            item_id: item,
            kind: "note".into(),
            comment: "  Read again.  ".into(),
            ..Default::default()
        });
        assert_eq!(note.comment, "Read again.");
        let order: Vec<i64> = db.with(|c| list(c, item)).unwrap().iter().map(|a| a.id).collect();
        assert_eq!(order, [note.id, high.id, low.id, late.id]);

        // Only the colour, the way it is drawn and the comment of an existing one change.
        assert_eq!((high.style.as_str(), high.author.as_str()), ("fill", "reader"));
        let changed = save(Annotation {
            id: high.id,
            color: "pink".into(),
            style: "underline".into(),
            author: "assistant".into(),
            comment: "why?".into(),
            quote: "other".into(),
            page: Some(9),
            ..Default::default()
        });
        assert_eq!(
            (changed.color.as_str(), changed.comment.as_str(), changed.quote.as_str(), changed.page),
            ("pink", "why?", "high on page one", Some(1))
        );
        assert_eq!((changed.style.as_str(), changed.author.as_str()), ("underline", "reader"));
        let kept = db.with(|c| get(c, high.id)).unwrap().unwrap();
        assert_eq!((kept.style.as_str(), kept.author.as_str()), ("underline", "reader"));

        // The assistant's marks say whose they are, and may be drawn as a frame.
        let boxed = save(Annotation {
            style: "box".into(),
            author: "assistant".into(),
            ..highlight(item, 4, 0.5, "the main result")
        });
        let boxed = db.with(|c| get(c, boxed.id)).unwrap().unwrap();
        assert_eq!((boxed.style.as_str(), boxed.author.as_str()), ("box", "assistant"));
        db.with(|c| delete(c, boxed.id)).unwrap();
        assert_eq!(db.with(|c| for_items(c, &[item, 999])).unwrap()[&item].len(), 4);

        assert_eq!(db.with(|c| delete(c, low.id)).unwrap(), Some(item));
        // Deleting the item takes its annotations with it.
        db.with(|c| items::delete(c, &[item])).unwrap();
        assert!(db.with(|c| list(c, item)).unwrap().is_empty());
    }

    #[test]
    fn refuses_what_makes_no_sense() {
        let (db, item) = setup();
        let try_save = |a: Annotation| db.with(|c| save(c, a, 1));
        assert!(
            try_save(Annotation { item_id: item, kind: "highlight".into(), page: Some(1), ..Default::default() })
                .is_err(),
            "no place on the page"
        );
        assert!(
            try_save(Annotation { item_id: item, kind: "note".into(), ..Default::default() }).is_err(),
            "an empty note"
        );
        assert!(try_save(Annotation { item_id: item, kind: "sticker".into(), ..Default::default() }).is_err());
        assert!(
            try_save(Annotation { item_id: item, kind: "drawing".into(), page: Some(1), ..Default::default() })
                .is_err(),
            "a drawing of nothing"
        );
        let odd = Annotation {
            color: "#ff0000".into(),
            style: "scribble".into(),
            author: "someone".into(),
            rects: vec![[0.1, 0.1, 0.2, 0.02], [5.0, 0.1, 0.2, 0.02], [0.1, 0.1, 0.0, 0.02]],
            ..highlight(item, 2, 0.1, "q")
        };
        let saved = try_save(odd).unwrap();
        assert_eq!((saved.color.as_str(), saved.rects.len()), ("yellow", 1));
        assert_eq!((saved.style.as_str(), saved.author.as_str()), ("fill", "reader"));
    }

    #[test]
    fn notes_are_found_by_their_words_wherever_they_are() {
        let (db, item) = setup();
        let note = |comment: &str, at: i64| {
            let a = Annotation { item_id: item, kind: "note".into(), comment: comment.into(), ..Default::default() };
            db.with(|c| save(c, a, at)).unwrap()
        };
        note("Compare with the Élan baseline", 100);
        db.with(|c| save(c, highlight(item, 3, 0.2, "the anode degrades at 100% load"), 200)).unwrap();
        note("Their baseline is weak", 300);
        let find = |q: &str| db.with(|c| search(c, q, 10)).unwrap();

        // Every word, in the comment or the quote, whatever the case; the latest first.
        assert_eq!(find("élan BASELINE").len(), 1);
        let both = find("baseline");
        assert_eq!(
            both.iter().map(|h| h.annotation.comment.as_str()).collect::<Vec<_>>(),
            ["Their baseline is weak", "Compare with the Élan baseline"]
        );
        let quoted = find("anode load");
        assert_eq!(
            (quoted.len(), quoted[0].annotation.page, quoted[0].title.as_str()),
            (1, Some(3), "A paper to read closely")
        );
        assert_eq!(find("baseline anode").len(), 0);
        // What means something to LIKE is looked for as written.
        assert_eq!((find("100%").len(), find("10_%").len(), find("   ").len()), (1, 0, 0));
        assert_eq!(db.with(|c| search(c, "baseline", 1)).unwrap().len(), 1);
    }

    #[test]
    fn a_diagram_keeps_what_it_is_made_of() {
        use crate::models::Shape;
        let (db, item) = setup();
        let shape = |kind: &str, x: f64, y: f64| Shape {
            kind: kind.into(),
            x,
            y,
            w: 0.1,
            h: 0.05,
            size: 0.012,
            ..Default::default()
        };
        let diagram = |shapes: Vec<Shape>| Annotation {
            item_id: item,
            kind: "diagram".into(),
            page: Some(2),
            shapes,
            author: "assistant".into(),
            ..Default::default()
        };
        let made = db
            .with(|c| {
                let shapes = vec![
                    Shape { text: "Encoder".into(), color: "teal".into(), ..shape("box", 0.2, 0.6) },
                    Shape {
                        kind: "line".into(),
                        points: vec![0.25, 0.65, 0.25, 0.8, 0.5, 0.8],
                        arrow: "end".into(),
                        ..Default::default()
                    },
                    shape("hexagon", 0.3, 0.3),
                    shape("box", 4.0, 0.3),
                    Shape { kind: "stroke".into(), points: vec![0.1, 0.1, 0.2], ..Default::default() },
                ];
                save(c, diagram(shapes), 100)
            })
            .unwrap();
        // What is no shape, off the page or half a point is dropped; a colour Scout has not is none.
        assert_eq!(made.shapes.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["box", "line"]);
        assert_eq!(
            (made.shapes[0].text.as_str(), made.shapes[0].color.as_str(), made.author.as_str()),
            ("Encoder", "", "assistant")
        );
        let [x, y, w, h] = made.rects[0];
        assert!(
            (x - 0.2).abs() < 1e-9 && (y - 0.6).abs() < 1e-9 && (w - 0.3).abs() < 1e-9 && (h - 0.2).abs() < 1e-9,
            "{:?}",
            made.rects
        );
        assert_eq!(db.with(|c| list(c, item)).unwrap()[0].shapes, made.shapes);
        // Moved on its page: the same shapes elsewhere, and its box with them. Anything else
        // sent for it (a comment alone, fewer shapes) leaves it where it is.
        let mut there = made.clone();
        for s in &mut there.shapes {
            s.x += 0.1;
            s.points.iter_mut().step_by(2).for_each(|x| *x += 0.1);
        }
        let moved = db.with(|c| save(c, Annotation { comment: "Moved".into(), ..there }, 200)).unwrap();
        assert!(
            (moved.rects[0][0] - 0.3).abs() < 1e-9
                && (moved.shapes[0].x - 0.3).abs() < 1e-9
                && moved.comment == "Moved"
        );
        let said =
            db.with(|c| save(c, Annotation { shapes: vec![], comment: "Said".into(), ..moved.clone() }, 300)).unwrap();
        assert_eq!((said.shapes, said.comment.as_str()), (moved.shapes.clone(), "Said"));
        assert_eq!(db.with(|c| list(c, item)).unwrap()[0].shapes, moved.shapes);
        // One with nothing in it, or on no page, is refused; other kinds keep no shapes.
        assert!(db.with(|c| save(c, diagram(vec![]), 100)).is_err());
        assert!(db.with(|c| save(c, Annotation { page: None, ..diagram(vec![shape("box", 0.1, 0.1)]) }, 100)).is_err());
        let note = Annotation { kind: "note".into(), comment: "x".into(), ..diagram(vec![shape("box", 0.1, 0.1)]) };
        assert!(db.with(|c| save(c, note, 100)).unwrap().shapes.is_empty());
    }

    #[test]
    fn a_drawing_keeps_its_lines_and_knows_its_place() {
        let (db, item) = setup();
        let save = |a: Annotation| db.with(|c| save(c, a, 100)).unwrap();
        let drawing = |strokes: Vec<Vec<f64>>| Annotation {
            item_id: item,
            kind: "drawing".into(),
            color: "pink".into(),
            page: Some(2),
            strokes,
            ..Default::default()
        };
        // A line off the page, half a point and a line with nothing to it are dropped.
        let made = save(drawing(vec![
            vec![0.2, 0.3, 0.4, 0.5, 0.6, 0.35],
            vec![0.1, 0.1, 7.0, 0.1],
            vec![0.1, 0.1, 0.2],
            vec![0.5, 0.5],
        ]));
        assert_eq!(made.strokes, [vec![0.2, 0.3, 0.4, 0.5, 0.6, 0.35]]);
        let [x, y, w, h] = made.rects[0];
        assert!((x - 0.2).abs() < 1e-9 && (y - 0.3).abs() < 1e-9 && (w - 0.4).abs() < 1e-9 && (h - 0.2).abs() < 1e-9);

        // Another line is added to it: its box grows, its page and colour stay.
        let more = save(Annotation {
            id: made.id,
            color: "pink".into(),
            page: Some(9),
            strokes: vec![made.strokes[0].clone(), vec![0.1, 0.8, 0.15, 0.9]],
            ..Default::default()
        });
        assert_eq!((more.strokes.len(), more.page, more.kind.as_str()), (2, Some(2), "drawing"));
        let kept = db.with(|c| get(c, made.id)).unwrap().unwrap();
        assert_eq!(kept.strokes.len(), 2);
        assert!((kept.rects[0][0] - 0.1).abs() < 1e-9 && (kept.rects[0][3] - 0.6).abs() < 1e-9);

        // A highlight has no lines, whatever is sent with it, and can be drawn in the newer ways.
        let mark = save(Annotation {
            strokes: vec![vec![0.1, 0.1, 0.2, 0.2]],
            style: "circle".into(),
            ..highlight(item, 1, 0.1, "q")
        });
        assert!(mark.strokes.is_empty());
        assert_eq!(mark.style, "circle");
        let changed = save(Annotation { id: mark.id, style: "strike".into(), ..mark.clone() });
        assert_eq!(changed.style, "strike");
    }

    #[test]
    fn the_inbox_search_reads_highlights_and_notes() {
        let (db, item) = setup();
        db.with(|c| save(c, highlight(item, 1, 0.1, "A Measured Baseline of 12%"), 1)).unwrap();
        let note = Annotation {
            item_id: item,
            kind: "note".into(),
            comment: "Ask about the Appendix".into(),
            ..Default::default()
        };
        db.with(|c| save(c, note, 1)).unwrap();
        let found = |q: &str| {
            let filter = crate::models::ItemFilter { search: Some(q.into()), ..Default::default() };
            db.with(|c| items::list(c, &filter)).unwrap().len()
        };
        assert_eq!(found("baseline"), 1, "a word of a highlight");
        assert_eq!(found("appendix closely"), 1, "one word from a note, one from the title");
        assert_eq!(found("12%"), 1);
        assert_eq!(found("nowhere"), 0);

        // Capitals outside ASCII match too, and an edited comment is searched as it now reads.
        let accented =
            Annotation { item_id: item, kind: "note".into(), comment: "ÉTUDE à relire".into(), ..Default::default() };
        let accented = db.with(|c| save(c, accented, 2)).unwrap();
        assert_eq!(found("étude"), 1);
        db.with(|c| save(c, Annotation { comment: "Über die Methode".into(), ..accented }, 3)).unwrap();
        assert_eq!((found("étude"), found("über")), (0, 1));
    }

    #[test]
    fn a_note_outlives_the_answer_it_was_saved_from() {
        let (db, item) = setup();
        let note = Annotation {
            item_id: item,
            kind: "note".into(),
            comment: "Kept from an answer.".into(),
            chat_id: Some(4242),
            ..Default::default()
        };
        // The conversation was cleared before the note was put back: no error, no dangling link.
        let saved = db.with(|c| save(c, note, 1)).unwrap();
        assert_eq!(saved.chat_id, None);
        assert_eq!(db.with(|c| list(c, item)).unwrap().len(), 1);
    }
}
