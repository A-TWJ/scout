//! Item exports (Markdown, BibTeX, CSV, JSON) and topic export/import.

use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, Context, Result};
use serde_json::Value;

use crate::models::{Annotation, Item, ItemId, Topic, TopicId};

pub const FORMATS: &[&str] = &["markdown", "bibtex", "csv", "json"];

pub fn extension(format: &str) -> &'static str {
    match format {
        "markdown" => "md",
        "bibtex" => "bib",
        "csv" => "csv",
        _ => "json",
    }
}

/// `notes`: the reader's highlights and notes by item; they go into the Markdown report.
pub fn render(
    format: &str,
    items: &[Item],
    topic_names: &HashMap<TopicId, String>,
    notes: &HashMap<ItemId, Vec<Annotation>>,
    today: &str,
) -> Result<String> {
    match format {
        "markdown" => Ok(markdown(items, topic_names, notes, today)),
        "bibtex" => Ok(bibtex(items)),
        "csv" => Ok(csv(items, topic_names)),
        "json" => Ok(serde_json::to_string_pretty(items)?),
        other => Err(anyhow!("Unknown export format \"{other}\". Use one of: {}.", FORMATS.join(", "))),
    }
}

// ------------------------------------------------------------------ markdown

pub(crate) fn tldr(it: &Item) -> Option<&str> {
    it.analysis
        .as_ref()
        .map(|a| a.tldr.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| it.triage.as_ref().map(|t| t.one_liner.as_str()).filter(|s| !s.is_empty()))
}

pub(crate) fn tags(it: &Item) -> Vec<String> {
    match (&it.analysis, &it.triage) {
        (Some(a), _) if !a.tags.is_empty() => a.tags.clone(),
        (_, Some(t)) => t.tags.clone(),
        _ => vec![],
    }
}

fn md_escape_inline(s: &str) -> String {
    s.replace('\n', " ").replace('[', "\\[").replace(']', "\\]")
}

fn markdown_item(out: &mut String, it: &Item) {
    let title = md_escape_inline(&it.title);
    if it.url.is_empty() {
        out.push_str(&format!("### {title}\n\n"));
    } else {
        out.push_str(&format!("### [{title}]({})\n\n", it.url));
    }
    let mut scores = vec![];
    if let Some(v) = it.value {
        scores.push(format!("Value **{v}**"));
    }
    if let Some(r) = it.risk {
        scores.push(format!("Risk **{r}**"));
    }
    if let Some(r) = it.relevance {
        scores.push(format!("Relevance {r}"));
    }
    if let Some(p) = &it.priority {
        scores.push(format!("`{p}`"));
    }
    if it.analysis.is_none() && it.triage.is_some() {
        scores.push("_(quick triage)_".into());
    }
    if !scores.is_empty() {
        out.push_str(&scores.join(" · "));
        out.push_str("  \n");
    }
    let meta: Vec<&str> =
        [it.authors.as_str(), it.venue.as_str(), it.source_label.as_str(), it.published.as_deref().unwrap_or("")]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
    if !meta.is_empty() {
        // A hard line break keeps "Also on" on its own line.
        let brk = if it.also_on.is_empty() { "" } else { "  " };
        out.push_str(&format!("_{}_{brk}\n", md_escape_inline(&meta.join(" · "))));
    }
    if !it.also_on.is_empty() {
        let links: Vec<String> = it
            .also_on
            .iter()
            .map(|c| {
                let label = md_escape_inline(if c.source_label.is_empty() { &c.source_kind } else { &c.source_label });
                if c.url.is_empty() {
                    label
                } else {
                    format!("[{label}]({})", c.url)
                }
            })
            .collect();
        out.push_str(&format!("Also on: {}\n", links.join(" · ")));
    }
    out.push('\n');
    if let Some(t) = tldr(it) {
        out.push_str(&format!("> {}\n\n", t.replace('\n', "\n> ")));
    }
    if let Some(a) = &it.analysis {
        if !a.why_it_matters.is_empty() {
            out.push_str(&format!("**Why it matters.** {}\n\n", a.why_it_matters.trim()));
        }
        let list = |out: &mut String, head: &str, v: &[String]| {
            if !v.is_empty() {
                out.push_str(&format!("**{head}**\n\n"));
                for x in v {
                    out.push_str(&format!("- {}\n", x.trim()));
                }
                out.push('\n');
            }
        };
        list(out, "Key points", &a.key_points);
        list(out, "Red flags", &a.red_flags);
        list(out, "Ideas to act on", &a.actionable_ideas);
    }
    let t = tags(it);
    if !t.is_empty() {
        out.push_str(&format!("Tags: {}\n\n", t.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(" ")));
    }
}

/// The marks on an item: notes on the item first, then highlights page by page, each quote with
/// the comment under it. Those the assistant made for the reader say so.
fn markdown_notes(out: &mut String, notes: &[Annotation]) {
    if notes.is_empty() {
        return;
    }
    out.push_str("**Highlights and notes**\n\n");
    for a in notes {
        let by = if a.author == "assistant" { "by the assistant" } else { "" };
        let page = match (a.page, by) {
            (Some(p), "") => format!(" (p. {p})"),
            (Some(p), by) => format!(" (p. {p}, {by})"),
            (None, "") => String::new(),
            (None, by) => format!(" ({by})"),
        };
        let quote = a.quote.split_whitespace().collect::<Vec<_>>().join(" ");
        if !quote.is_empty() {
            out.push_str(&format!("> {quote}{page}\n\n"));
        }
        let comment = a.comment.trim();
        if !comment.is_empty() {
            let what = match a.kind.as_str() {
                "drawing" => "Drawing",
                "diagram" => "Diagram",
                _ => "Note",
            };
            let lead = if quote.is_empty() && !page.is_empty() { format!("{what}{page}: ") } else { String::new() };
            out.push_str(&format!("{lead}{comment}\n\n"));
        }
    }
}

pub fn markdown(
    items: &[Item],
    topic_names: &HashMap<TopicId, String>,
    notes: &HashMap<ItemId, Vec<Annotation>>,
    today: &str,
) -> String {
    let mut out = format!("# Scout report\n\n_{today} · {} item(s)_\n\n", items.len());
    let mut order: Vec<TopicId> = vec![];
    for it in items {
        if !order.contains(&it.topic_id) {
            order.push(it.topic_id);
        }
    }
    for tid in order {
        if let Some(name) = topic_names.get(&tid) {
            out.push_str(&format!("## {name}\n\n"));
        }
        for it in items.iter().filter(|i| i.topic_id == tid) {
            markdown_item(&mut out, it);
            markdown_notes(&mut out, notes.get(&it.id).map(Vec::as_slice).unwrap_or_default());
        }
    }
    out
}

// ------------------------------------------------------------------ bibtex

fn bib_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '{' | '}' | '&' | '%' | '$' | '#' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            '\n' | '\r' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn authors_list(s: &str) -> Vec<String> {
    // A lone "Doe, John" (as some feeds write it) is one person, not two.
    if let Some((last, first)) = s.split_once(',') {
        let (last, first) = (last.trim(), first.trim());
        if !s.contains(';')
            && !first.contains(',')
            && !last.is_empty()
            && !first.is_empty()
            && !last.contains(char::is_whitespace)
        {
            return vec![format!("{last}, {first}")];
        }
    }
    let sep = if s.contains(';') { ';' } else { ',' };
    s.split(sep).map(|a| a.trim().to_string()).filter(|a| !a.is_empty() && a != "et al.").collect()
}

fn ascii_word(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase()
}

fn bib_key(it: &Item, year: &str) -> String {
    let surname = authors_list(&it.authors)
        .first()
        .and_then(|a| match a.split_once(',') {
            Some((last, _)) => Some(ascii_word(last)),
            None => a.split_whitespace().last().map(ascii_word),
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "anon".into());
    let word = it.title.split_whitespace().map(ascii_word).find(|w| w.len() > 3).unwrap_or_else(|| "item".into());
    format!("{surname}{year}{word}")
}

pub fn bibtex(items: &[Item]) -> String {
    let mut out = String::new();
    let mut used: HashSet<String> = HashSet::new();
    for it in items {
        let year = it
            .published
            .as_deref()
            .and_then(|p| p.get(..4))
            .filter(|y| y.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or("");
        let base = bib_key(it, year);
        let mut key = base.clone();
        let mut n = 0u8;
        while used.contains(&key) {
            key = format!("{base}{}", (b'a' + n % 26) as char);
            n += 1;
        }
        used.insert(key.clone());

        let ext = it.external_id.as_str();
        let arxiv = ext.strip_prefix("arxiv:");
        let doi = ext.strip_prefix("doi:");
        let kind = if arxiv.is_none() && !it.venue.is_empty() { "article" } else { "misc" };
        let mut fields: Vec<(&str, String)> = vec![("title", format!("{{{}}}", bib_escape(&it.title)))];
        let authors = authors_list(&it.authors);
        if !authors.is_empty() {
            fields.push(("author", bib_escape(&authors.join(" and "))));
        }
        if !year.is_empty() {
            fields.push(("year", year.to_string()));
        }
        if kind == "article" {
            fields.push(("journal", bib_escape(&it.venue)));
        }
        if let Some(id) = arxiv {
            fields.push(("eprint", bib_escape(id)));
            fields.push(("archivePrefix", "arXiv".into()));
        }
        if let Some(d) = doi {
            fields.push(("doi", bib_escape(d)));
        }
        if !it.url.is_empty() {
            fields.push(("url", it.url.replace(['{', '}'], "")));
        }
        if let Some(t) = tldr(it) {
            fields.push(("note", bib_escape(t)));
        }
        out.push_str(&format!("@{kind}{{{key},\n"));
        let lines: Vec<String> = fields.iter().map(|(k, v)| format!("  {k} = {{{v}}}")).collect();
        out.push_str(&lines.join(",\n"));
        out.push_str("\n}\n\n");
    }
    out
}

// ------------------------------------------------------------------ csv

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv(items: &[Item], topic_names: &HashMap<TopicId, String>) -> String {
    let mut out = String::from(
        "id,topic,title,authors,venue,source,published,url,pdf_url,value,risk,relevance,priority,status,starred,tags,summary\n",
    );
    let num = |v: Option<u8>| v.map(|x| x.to_string()).unwrap_or_default();
    for it in items {
        let row = [
            it.id.to_string(),
            topic_names.get(&it.topic_id).cloned().unwrap_or_default(),
            it.title.clone(),
            it.authors.clone(),
            it.venue.clone(),
            it.source_label.clone(),
            it.published.clone().unwrap_or_default(),
            it.url.clone(),
            it.pdf_url.clone().unwrap_or_default(),
            num(it.value),
            num(it.risk),
            num(it.relevance),
            it.priority.clone().unwrap_or_default(),
            it.status.as_str().to_string(),
            it.starred.to_string(),
            tags(it).join("; "),
            tldr(it).unwrap_or("").to_string(),
        ];
        out.push_str(&row.iter().map(|f| csv_field(f)).collect::<Vec<_>>().join(","));
        out.push('\n');
    }
    out
}

// ------------------------------------------------------------------ topics

const TOPIC_FORMAT: &str = "scout-topic";

/// Shareable JSON: no ids, timestamps, channel ids or secrets.
pub fn topic_to_json(topic: &Topic) -> Result<String> {
    let mut t = topic.clone();
    t.id = 0;
    t.created_at = 0;
    t.last_scan = None;
    t.notify.channel_ids.clear();
    for s in &mut t.sources {
        s.id.clear();
    }
    let doc = serde_json::json!({ "format": TOPIC_FORMAT, "version": 1, "topic": t });
    Ok(serde_json::to_string_pretty(&doc)?)
}

/// Accepts the export wrapper or a bare topic object. The result is unsaved (id 0).
pub fn topic_from_json(json: &str) -> Result<Topic> {
    let v: Value = serde_json::from_str(json.trim()).context("This is not valid JSON.")?;
    let body = match v.get("topic") {
        Some(t) if v.get("format").and_then(Value::as_str) == Some(TOPIC_FORMAT) => t.clone(),
        _ => v,
    };
    if !body.is_object() {
        return Err(anyhow!("This file does not contain a Scout topic."));
    }
    let mut t: Topic = serde_json::from_value(body).context("This file does not contain a valid Scout topic")?;
    if t.name.trim().is_empty() {
        return Err(anyhow!("The topic has no name."));
    }
    t.id = 0;
    t.created_at = 0;
    t.last_scan = None;
    t.notify.channel_ids.clear();
    for s in &mut t.sources {
        s.id.clear();
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Analysis, ItemCopy, SourceConfig, Triage};

    #[test]
    fn authors_list_keeps_a_lone_last_first_name_together() {
        assert_eq!(authors_list("Doe, John"), ["Doe, John"]);
        assert_eq!(authors_list("Doe, John A."), ["Doe, John A."]);
        assert_eq!(authors_list("Ada Lovelace, Alan Turing"), ["Ada Lovelace", "Alan Turing"]);
        assert_eq!(authors_list("Lovelace, A; Turing, A"), ["Lovelace, A", "Turing, A"]);
        assert_eq!(authors_list("Ada, Bob, Carol"), ["Ada", "Bob", "Carol"]);
        let it = Item { authors: "Doe, John".into(), title: "Some title here".into(), ..Item::default() };
        assert_eq!(bib_key(&it, "2026"), "doe2026some");
    }

    fn sample() -> Vec<Item> {
        vec![
            Item {
                id: 1,
                topic_id: 7,
                external_id: "arxiv:2401.01234".into(),
                title: "Fast {Vector} Units & More".into(),
                authors: "Ada Lovelace, Alan Turing".into(),
                url: "https://arxiv.org/abs/2401.01234".into(),
                published: Some("2024-01-03".into()),
                value: Some(80),
                risk: Some(20),
                priority: Some("must-read".into()),
                analysis: Some(Analysis {
                    tldr: "Vectors, \"fast\".".into(),
                    key_points: vec!["kp".into()],
                    ..Default::default()
                }),
                also_on: vec![ItemCopy {
                    source_label: "Hacker News".into(),
                    url: "https://news.ycombinator.com/item?id=1".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Item {
                id: 2,
                topic_id: 7,
                external_id: "doi:10.1/x".into(),
                title: "Lovelace notes on engines".into(),
                authors: "Ada Lovelace".into(),
                venue: "J. Engines".into(),
                published: Some("2024-05-01".into()),
                triage: Some(Triage { one_liner: "quick".into(), tags: vec!["a".into()], ..Default::default() }),
                ..Default::default()
            },
        ]
    }

    fn names() -> HashMap<TopicId, String> {
        HashMap::from([(7, "CPUs".to_string())])
    }

    #[test]
    fn markdown_report() {
        let notes = HashMap::from([(
            sample()[0].id,
            vec![
                Annotation { kind: "note".into(), comment: "Compare with last year's.".into(), ..Default::default() },
                Annotation {
                    kind: "highlight".into(),
                    page: Some(4),
                    quote: "a  clear
result"
                        .into(),
                    comment: "Check the baseline.".into(),
                    ..Default::default()
                },
                Annotation { kind: "note".into(), page: Some(7), comment: "Unclear.".into(), ..Default::default() },
                Annotation {
                    kind: "highlight".into(),
                    author: "assistant".into(),
                    page: Some(9),
                    quote: "the main result".into(),
                    ..Default::default()
                },
            ],
        )]);
        let md = markdown(&sample(), &names(), &notes, "2026-12-11");
        assert!(
            md.contains(
                "**Highlights and notes**

Compare with last year's.

> a clear result (p. 4)

Check the baseline.

Note (p. 7): Unclear.

> the main result (p. 9, by the assistant)

"
            ),
            "{md}"
        );
        assert!(md.contains("## CPUs"));
        assert!(md.contains("### [Fast {Vector} Units & More](https://arxiv.org/abs/2401.01234)"));
        assert!(md.contains("Value **80** · Risk **20** · `must-read`"));
        assert!(md.contains("> Vectors"));
        assert!(md.contains("- kp"));
        assert!(md.contains("_(quick triage)_"));
        assert!(md.contains(
            "_Ada Lovelace, Alan Turing · 2024-01-03_  \nAlso on: [Hacker News](https://news.ycombinator.com/item?id=1)\n"
        ));
        assert!(md.contains("_Ada Lovelace · J. Engines · 2024-05-01_\n\n"));
    }

    #[test]
    fn bibtex_entries() {
        let b = bibtex(&sample());
        assert!(b.contains("@misc{lovelace2024fast,"));
        assert!(b.contains("eprint = {2401.01234}"));
        assert!(b.contains("title = {{Fast \\{Vector\\} Units \\& More}}"));
        assert!(b.contains("author = {Ada Lovelace and Alan Turing}"));
        assert!(b.contains("@article{lovelace2024lovelace,"));
        assert!(b.contains("doi = {10.1/x}"));
    }

    #[test]
    fn csv_quotes() {
        let c = csv(&sample(), &names());
        let mut lines = c.lines();
        assert!(lines.next().unwrap().starts_with("id,topic,title"));
        let first = lines.next().unwrap();
        assert!(first.starts_with("1,CPUs,Fast {Vector} Units & More,\"Ada Lovelace, Alan Turing\""));
        assert!(first.ends_with("\"Vectors, \"\"fast\"\".\""));
        assert!(render("json", &sample(), &names(), &HashMap::new(), "").unwrap().contains("\"externalId\""));
        assert!(render("xml", &sample(), &names(), &HashMap::new(), "").is_err());
    }

    #[test]
    fn topic_round_trip_strips_ids() {
        let mut t = Topic { id: 5, name: "X".into(), created_at: 9, last_scan: Some(3), ..Default::default() };
        t.notify.channel_ids = vec!["c".into()];
        t.sources = vec![SourceConfig { id: "u".into(), kind: "rss".into(), ..Default::default() }];
        let json = topic_to_json(&t).unwrap();
        assert!(!json.contains("\"u\""));
        let back = topic_from_json(&json).unwrap();
        assert_eq!(back.id, 0);
        assert_eq!(back.name, "X");
        assert!(back.notify.channel_ids.is_empty());
        assert_eq!(back.sources[0].kind, "rss");
        // a bare topic object works too
        assert_eq!(topic_from_json(r#"{"name":"Bare"}"#).unwrap().name, "Bare");
        assert!(topic_from_json("[1]").is_err());
        assert!(topic_from_json(r#"{"name":""}"#).is_err());
    }
}
