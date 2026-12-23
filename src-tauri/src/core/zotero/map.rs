//! Scout items as Zotero Web API item objects, and the parsing of Zotero's answers.

use serde_json::{json, Map, Value};

use crate::core::export;
use crate::models::{Item, ZoteroAccount};
use crate::sources::util;

/// What to include besides the item's own metadata.
#[derive(Debug, Clone, Default)]
pub struct MapOptions {
    pub include_tags: bool,
    /// Target collection key; None = library root.
    pub collection: Option<String>,
}

const RESEARCH_KINDS: &[&str] =
    &["arxiv", "openalex", "citations", "author", "semantic_scholar", "pubmed", "europepmc", "crossref", "local"];

/// Name parts that belong to the last name ("Ludwig van Beethoven").
const PARTICLES: &[&str] =
    &["van", "von", "de", "der", "den", "da", "di", "du", "del", "della", "dos", "la", "le", "ter"];

/// Words that mark a creator as an organisation, kept as one name.
const ORG_WORDS: &[&str] = &[
    "inc",
    "inc.",
    "ltd",
    "ltd.",
    "llc",
    "corp",
    "corp.",
    "corporation",
    "company",
    "university",
    "institute",
    "laboratory",
    "lab",
    "labs",
    "team",
    "group",
    "foundation",
    "association",
    "society",
    "consortium",
    "council",
    "committee",
    "agency",
    "project",
    "collaboration",
    "department",
    "news",
    "press",
    "&",
    "and",
];

/// The arXiv id of an item, from its id or its links.
pub fn arxiv_id(it: &Item) -> Option<String> {
    if let Some(id) = it.external_id.strip_prefix("arxiv:") {
        return Some(id.to_string());
    }
    [Some(it.url.as_str()), it.pdf_url.as_deref()].into_iter().flatten().find_map(util::arxiv_id_from_url)
}

/// The DOI of an item, from its id or a doi.org link.
pub fn doi(it: &Item) -> Option<String> {
    if let Some(d) = it.external_id.strip_prefix("doi:") {
        return util::normalize_doi(d);
    }
    let url = it.url.to_ascii_lowercase();
    if url.contains("doi.org/10.") {
        return util::normalize_doi(&it.url);
    }
    None
}

/// The Zotero item type for an item.
pub fn item_type(it: &Item) -> &'static str {
    match it.source_kind.as_str() {
        "youtube" => return "videoRecording",
        "github" => return "computerProgram",
        "hackernews" | "reddit" => return "forumPost",
        _ => {}
    }
    if arxiv_id(it).is_some() {
        return "preprint";
    }
    let research = RESEARCH_KINDS.contains(&it.source_kind.as_str());
    if doi(it).is_some() || (research && !it.venue.trim().is_empty()) {
        return "journalArticle";
    }
    match it.source_kind.as_str() {
        _ if research => "preprint",
        "google_news" => "newspaperArticle",
        "rss" => "blogPost",
        _ => "webpage",
    }
}

/// The creator type Zotero expects for the main creators of an item type.
fn creator_type(item_type: &str) -> &'static str {
    match item_type {
        "computerProgram" => "programmer",
        "videoRecording" => "director",
        _ => "author",
    }
}

/// Splits one person's name: "Last, First", "First Last", a single name or an organisation.
pub fn creator(name: &str, creator_type: &str) -> Value {
    let name = name.trim();
    if let Some((last, first)) = name.split_once(',') {
        let (last, first) = (last.trim(), first.trim());
        if !last.is_empty() && !first.is_empty() {
            return json!({ "creatorType": creator_type, "firstName": first, "lastName": last });
        }
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let is_org = words.iter().any(|w| ORG_WORDS.contains(&w.to_lowercase().as_str()));
    if words.len() < 2 || is_org {
        return json!({ "creatorType": creator_type, "name": name });
    }
    // The last word plus any particles before it form the last name.
    let mut split = words.len() - 1;
    while split > 1 && PARTICLES.contains(&words[split - 1].to_lowercase().as_str()) {
        split -= 1;
    }
    json!({
        "creatorType": creator_type,
        "firstName": words[..split].join(" "),
        "lastName": words[split..].join(" "),
    })
}

/// The creators of an item. Forum, code and video sources report user, owner or channel
/// names, which are kept whole.
pub fn creators(it: &Item, item_type: &str) -> Vec<Value> {
    let kind = creator_type(item_type);
    let whole = matches!(it.source_kind.as_str(), "hackernews" | "reddit" | "github" | "youtube");
    export::authors_list(&it.authors)
        .iter()
        .map(|a| if whole { json!({ "creatorType": kind, "name": a }) } else { creator(a, kind) })
        .collect()
}

/// "YYYY-MM-DD" for Zotero's date field, from whatever date the source reported.
pub fn zotero_date(published: Option<&str>) -> Option<String> {
    published.and_then(util::parse_date)
}

/// Tags for the item: Scout's tags plus the Value and Risk scores.
pub fn tags(it: &Item) -> Vec<Value> {
    let mut out: Vec<String> =
        export::tags(it).into_iter().map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
    if let Some(v) = it.value {
        out.push(format!("Value: {v}"));
    }
    if let Some(r) = it.risk {
        out.push(format!("Risk: {r}"));
    }
    let mut seen = std::collections::HashSet::new();
    out.into_iter().filter(|t| seen.insert(t.to_lowercase())).map(|t| json!({ "tag": t })).collect()
}

fn set(obj: &mut Map<String, Value>, key: &str, value: &str) {
    let v = value.trim();
    if !v.is_empty() {
        obj.insert(key.into(), Value::String(v.to_string()));
    }
}

/// The Zotero item object for a Scout item.
pub fn item_json(it: &Item, opts: &MapOptions) -> Value {
    let ty = item_type(it);
    let mut o = Map::new();
    o.insert("itemType".into(), json!(ty));
    set(&mut o, "title", &it.title);
    o.insert("creators".into(), Value::Array(creators(it, ty)));
    set(&mut o, "abstractNote", &it.abstract_text);
    set(&mut o, "url", &it.url);
    if let Some(d) = zotero_date(it.published.as_deref()) {
        o.insert("date".into(), json!(d));
    }
    if let Some(d) = util::date_from_unix(it.fetched_at).filter(|_| it.fetched_at > 0) {
        o.insert("accessDate".into(), json!(d));
    }
    let venue = it.venue.trim();
    // A PDF from the user's files has no site to name ("Your files" is Scout's label).
    let label = if it.source_kind == "local" { "" } else { it.source_label.trim() };
    let site = if venue.is_empty() { label } else { venue };
    match ty {
        "preprint" => match arxiv_id(it) {
            Some(id) => {
                o.insert("repository".into(), json!("arXiv"));
                o.insert("archiveID".into(), json!(format!("arXiv:{id}")));
                let d = doi(it).unwrap_or_else(|| format!("10.48550/arXiv.{id}"));
                o.insert("DOI".into(), json!(d));
            }
            None => {
                set(&mut o, "repository", site);
                if let Some(d) = doi(it) {
                    o.insert("DOI".into(), json!(d));
                }
            }
        },
        "journalArticle" => {
            set(&mut o, "publicationTitle", venue);
            if let Some(d) = doi(it) {
                o.insert("DOI".into(), json!(d));
            }
        }
        "newspaperArticle" => set(&mut o, "publicationTitle", site),
        "blogPost" => set(&mut o, "blogTitle", site),
        "forumPost" => set(&mut o, "forumTitle", it.source_label.trim()),
        "webpage" => set(&mut o, "websiteTitle", site),
        "computerProgram" => {
            if let Some((_, tag)) = it.external_id.strip_prefix("ghrelease:").and_then(|r| r.rsplit_once('@')) {
                set(&mut o, "versionNumber", tag);
            }
        }
        _ => {}
    }
    o.insert("tags".into(), Value::Array(if opts.include_tags { tags(it) } else { vec![] }));
    o.insert("collections".into(), json!(opts.collection.iter().collect::<Vec<_>>()));
    Value::Object(o)
}

/// A child note holding the item's TL;DR, or None when there is none.
pub fn note_json(it: &Item, parent_key: &str) -> Option<Value> {
    let tldr = export::tldr(it)?.trim();
    if tldr.is_empty() {
        return None;
    }
    let body: Vec<String> = tldr
        .split("\n\n")
        .map(|p| format!("<p>{}</p>", html_escape::encode_text(p.trim()).replace('\n', "<br>")))
        .collect();
    Some(json!({
        "itemType": "note",
        "parentItem": parent_key,
        "note": format!("<h2>Scout summary</h2>\n{}", body.join("\n")),
        "tags": [],
    }))
}

/// Zotero's answer to a write request, by index of the uploaded objects.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct WriteResult {
    /// Index and key of each object created (or found unchanged).
    pub created: Vec<(usize, String)>,
    /// Index and reason of each object that was not saved.
    pub failed: Vec<(usize, String)>,
}

/// Reads a write response for `count` uploaded objects. Objects the answer does not
/// mention are reported as failed.
pub fn parse_write_response(v: &Value, count: usize) -> WriteResult {
    let entries = |name: &str| -> Vec<(usize, &Value)> {
        v.get(name)
            .and_then(Value::as_object)
            .map(|m| {
                m.iter().filter_map(|(k, v)| k.parse::<usize>().ok().filter(|i| *i < count).map(|i| (i, v))).collect()
            })
            .unwrap_or_default()
    };
    let mut out = WriteResult::default();
    let mut done = vec![false; count];
    // "successful" holds the saved objects; "success" and "unchanged" hold bare keys.
    for (i, obj) in entries("successful") {
        if let Some(key) = obj.get("key").and_then(Value::as_str) {
            out.created.push((i, key.to_string()));
            done[i] = true;
        }
    }
    for name in ["success", "unchanged"] {
        for (i, key) in entries(name) {
            if let (false, Some(key)) = (done[i], key.as_str()) {
                out.created.push((i, key.to_string()));
                done[i] = true;
            }
        }
    }
    for (i, err) in entries("failed") {
        if !done[i] {
            let msg = err.get("message").and_then(Value::as_str).unwrap_or("rejected by Zotero").trim();
            let code = err.get("code").and_then(Value::as_u64);
            out.failed.push((i, code.map(|c| format!("{msg} ({c})")).unwrap_or_else(|| msg.to_string())));
            done[i] = true;
        }
    }
    for (i, d) in done.iter().enumerate() {
        if !d {
            out.failed.push((i, "Zotero did not report this item".into()));
        }
    }
    out.created.sort();
    out.failed.sort();
    out
}

/// The account behind a key, from the `/keys/current` answer. Fails when the key cannot
/// write to the personal library.
pub fn parse_key_info(v: &Value) -> anyhow::Result<ZoteroAccount> {
    let user_id = v.get("userID").and_then(Value::as_u64).filter(|id| *id > 0);
    let Some(user_id) = user_id else {
        anyhow::bail!("Zotero did not say which account this key belongs to.");
    };
    let user = v.pointer("/access/user");
    let flag = |name: &str| user.and_then(|u| u.get(name)).and_then(Value::as_bool).unwrap_or(false);
    if !flag("library") || !flag("write") {
        anyhow::bail!(
            "This key cannot write to your Zotero library. Create a key with \"Allow library access\" and \"Allow write access\"."
        );
    }
    let username = v.get("username").and_then(Value::as_str).unwrap_or_default().to_string();
    Ok(ZoteroAccount { user_id, username })
}

/// Collections with their full paths ("Parent / Child"), sorted by path.
pub fn parse_collections(v: &Value) -> Vec<crate::models::ZoteroCollection> {
    let list = v.as_array().cloned().unwrap_or_default();
    let mut by_key: std::collections::HashMap<String, (String, Option<String>)> = std::collections::HashMap::new();
    for c in &list {
        let data = c.get("data").unwrap_or(c);
        let Some(key) = data.get("key").and_then(Value::as_str) else { continue };
        let name = data.get("name").and_then(Value::as_str).unwrap_or(key).to_string();
        let parent = data.get("parentCollection").and_then(Value::as_str).map(str::to_string);
        by_key.insert(key.to_string(), (name, parent));
    }
    let mut out: Vec<crate::models::ZoteroCollection> = by_key
        .keys()
        .map(|key| {
            let mut parts = vec![];
            let mut cur = Some(key.clone());
            // Bounded walk up the tree, so a cycle cannot loop forever.
            while let Some(k) = cur.take().filter(|_| parts.len() < 20) {
                if let Some((name, parent)) = by_key.get(&k) {
                    parts.push(name.clone());
                    cur = parent.clone();
                }
            }
            parts.reverse();
            crate::models::ZoteroCollection { key: key.clone(), name: parts.join(" / ") }
        })
        .collect();
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.key.cmp(&b.key)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{Analysis, Triage};

    fn item(kind: &str, ext: &str) -> Item {
        Item {
            id: 1,
            external_id: ext.into(),
            source_kind: kind.into(),
            source_label: "Label".into(),
            title: "A title".into(),
            authors: "Ada Lovelace, Alan Turing".into(),
            abstract_text: "Abstract.".into(),
            url: "https://example.org/x".into(),
            published: Some("2024-01-03".into()),
            fetched_at: 1_704_326_400,
            ..Default::default()
        }
    }

    fn opts() -> MapOptions {
        MapOptions { include_tags: true, collection: None }
    }

    #[test]
    fn arxiv_paper_is_a_preprint() {
        let it = Item { url: "https://arxiv.org/abs/2401.01234v2".into(), ..item("arxiv", "arxiv:2401.01234") };
        let v = item_json(&it, &opts());
        assert_eq!(v["itemType"], "preprint");
        assert_eq!(v["repository"], "arXiv");
        assert_eq!(v["archiveID"], "arXiv:2401.01234");
        assert_eq!(v["DOI"], "10.48550/arXiv.2401.01234");
        assert_eq!(v["date"], "2024-01-03");
        assert_eq!(v["accessDate"], "2024-01-04");
        assert_eq!(v["abstractNote"], "Abstract.");
        assert_eq!(v["creators"][0], json!({"creatorType": "author", "firstName": "Ada", "lastName": "Lovelace"}));
        assert_eq!(v["collections"], json!([]));
        // An arXiv link found by another research source also makes a preprint.
        let s2 = Item { url: "https://arxiv.org/pdf/2402.00002.pdf".into(), ..item("semantic_scholar", "s2:p1") };
        assert_eq!(item_json(&s2, &opts())["archiveID"], "arXiv:2402.00002");
    }

    #[test]
    fn papers_with_doi_or_venue_are_journal_articles() {
        let it = Item { venue: "J. Engines".into(), ..item("crossref", "doi:10.1000/ABC") };
        let v = item_json(&it, &opts());
        assert_eq!(v["itemType"], "journalArticle");
        assert_eq!(v["DOI"], "10.1000/abc");
        assert_eq!(v["publicationTitle"], "J. Engines");
        assert!(v.get("repository").is_none());
        let pub_med = Item { venue: "Nature Medicine".into(), ..item("pubmed", "pubmed:1") };
        assert_eq!(item_type(&pub_med), "journalArticle");
        assert!(item_json(&pub_med, &opts()).get("DOI").is_none());
        let doi_link = Item { url: "https://doi.org/10.1/Xy".into(), ..item("rss", "rss:https://doi.org/10.1/Xy") };
        assert_eq!(item_type(&doi_link), "journalArticle");
        assert_eq!(doi(&doi_link).as_deref(), Some("10.1/xy"));
        // A research item with neither is a preprint in its source's repository.
        let bare = Item { source_label: "OpenAlex".into(), ..item("openalex", "openalex:W1") };
        let v = item_json(&bare, &opts());
        assert_eq!(v["itemType"], "preprint");
        assert_eq!(v["repository"], "OpenAlex");
        // A PDF from the user's files is a preprint too, without Scout's label as repository.
        let local = Item { source_label: "Your files".into(), url: String::new(), ..item("local", "file:0123abcd") };
        let v = item_json(&local, &opts());
        assert_eq!(v["itemType"], "preprint");
        assert!(v.get("repository").is_none() && v.get("url").is_none());
        let local_arxiv = Item { url: "https://arxiv.org/abs/2401.01234".into(), ..local };
        assert_eq!(item_json(&local_arxiv, &opts())["archiveID"], "arXiv:2401.01234");
    }

    #[test]
    fn news_forums_code_and_video() {
        let news = Item { venue: "The Register".into(), ..item("google_news", "gnews:1") };
        let v = item_json(&news, &opts());
        assert_eq!(
            (v["itemType"].as_str(), v["publicationTitle"].as_str()),
            (Some("newspaperArticle"), Some("The Register"))
        );
        let blog = Item { venue: String::new(), source_label: "Chips and Cheese".into(), ..item("rss", "rss:x") };
        assert_eq!(item_json(&blog, &opts())["blogTitle"], "Chips and Cheese");

        let hn = Item { authors: "pg".into(), source_label: "Hacker News".into(), ..item("hackernews", "hn:1") };
        let v = item_json(&hn, &opts());
        assert_eq!(v["itemType"], "forumPost");
        assert_eq!(v["forumTitle"], "Hacker News");
        assert_eq!(v["creators"], json!([{"creatorType": "author", "name": "pg"}]));
        // A forum post about an arXiv paper is still the post.
        let hn_paper = Item { url: "https://arxiv.org/abs/2401.01234".into(), ..hn.clone() };
        assert_eq!(item_type(&hn_paper), "forumPost");
        let reddit = Item { authors: "u/some one".into(), ..item("reddit", "reddit:abc") };
        assert_eq!(item_json(&reddit, &opts())["creators"][0]["name"], "u/some one");

        let repo = Item { authors: "acme".into(), ..item("github", "github:acme/rocket") };
        let v = item_json(&repo, &opts());
        assert_eq!(v["itemType"], "computerProgram");
        assert_eq!(v["creators"], json!([{"creatorType": "programmer", "name": "acme"}]));
        let release = item("github", "ghrelease:acme/rocket@v1.2.0");
        assert_eq!(item_json(&release, &opts())["versionNumber"], "v1.2.0");

        let video = Item { authors: "Asianometry".into(), ..item("youtube", "youtube:abc") };
        let v = item_json(&video, &opts());
        assert_eq!(v["itemType"], "videoRecording");
        assert_eq!(v["creators"], json!([{"creatorType": "director", "name": "Asianometry"}]));

        let other = Item { venue: String::new(), ..item("custom", "x:1") };
        let v = item_json(&other, &opts());
        assert_eq!((v["itemType"].as_str(), v["websiteTitle"].as_str()), (Some("webpage"), Some("Label")));
    }

    #[test]
    fn splits_author_names() {
        let c = |n: &str| creator(n, "author");
        assert_eq!(c("Lovelace, Ada"), json!({"creatorType": "author", "firstName": "Ada", "lastName": "Lovelace"}));
        assert_eq!(
            c("Ada King Lovelace"),
            json!({"creatorType": "author", "firstName": "Ada King", "lastName": "Lovelace"})
        );
        assert_eq!(
            c("Ludwig van Beethoven"),
            json!({"creatorType": "author", "firstName": "Ludwig", "lastName": "van Beethoven"})
        );
        assert_eq!(c("Plato"), json!({"creatorType": "author", "name": "Plato"}));
        assert_eq!(c("OpenAI Research Team"), json!({"creatorType": "author", "name": "OpenAI Research Team"}));
        assert_eq!(c("Johnson & Johnson"), json!({"creatorType": "author", "name": "Johnson & Johnson"}));
        // Semicolon lists keep "Last, First" names together; "et al." is dropped.
        let it = Item { authors: "Lovelace, Ada; Turing, Alan".into(), ..item("crossref", "doi:10.1/x") };
        let list = creators(&it, "journalArticle");
        let names: Vec<&str> = list.iter().map(|c| c["lastName"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["Lovelace", "Turing"]);
        let it = Item { authors: "Ada Lovelace, Alan Turing, et al.".into(), ..it };
        assert_eq!(creators(&it, "journalArticle").len(), 2);
        assert!(creators(&Item { authors: String::new(), ..it.clone() }, "journalArticle").is_empty());
        // A feed's lone "Last, First" author is one person.
        let it = Item { authors: "Doe, John".into(), ..it };
        assert_eq!(
            creators(&it, "blogPost"),
            vec![json!({"creatorType": "author", "firstName": "John", "lastName": "Doe"})]
        );
    }

    #[test]
    fn formats_dates() {
        assert_eq!(zotero_date(Some("2024-03-05")).as_deref(), Some("2024-03-05"));
        assert_eq!(zotero_date(Some("Tue, 05 Mar 2024 10:00:00 GMT")).as_deref(), Some("2024-03-05"));
        assert_eq!(zotero_date(Some("2024")).as_deref(), Some("2024-01-01"));
        assert_eq!(zotero_date(Some("soon")), None);
        assert_eq!(zotero_date(None), None);
        let undated = Item { published: None, fetched_at: 0, ..item("rss", "rss:x") };
        let v = item_json(&undated, &opts());
        assert!(v.get("date").is_none() && v.get("accessDate").is_none());
    }

    #[test]
    fn tags_collection_and_note() {
        let it = Item {
            value: Some(80),
            risk: Some(20),
            analysis: Some(Analysis {
                tags: vec!["chips".into(), " ".into(), "Chips".into()],
                tldr: "Fast <vector> units & more.\n\nSecond line".into(),
                ..Default::default()
            }),
            ..item("arxiv", "arxiv:2401.01234")
        };
        let v = item_json(&it, &MapOptions { include_tags: true, collection: Some("COLL1234".into()) });
        assert_eq!(v["tags"], json!([{"tag": "chips"}, {"tag": "Value: 80"}, {"tag": "Risk: 20"}]));
        assert_eq!(v["collections"], json!(["COLL1234"]));
        assert_eq!(item_json(&it, &MapOptions::default())["tags"], json!([]));

        let note = note_json(&it, "PARENT12").unwrap();
        assert_eq!(note["itemType"], "note");
        assert_eq!(note["parentItem"], "PARENT12");
        let html = note["note"].as_str().unwrap();
        assert!(html.contains("<p>Fast &lt;vector&gt; units &amp; more.</p>\n<p>Second line</p>"), "{html}");
        // Triage one-liner is used without an analysis; nothing at all gives no note.
        let quick =
            Item { triage: Some(Triage { one_liner: "Quick".into(), ..Default::default() }), ..item("rss", "rss:x") };
        assert!(note_json(&quick, "K").unwrap()["note"].as_str().unwrap().contains("<p>Quick</p>"));
        assert!(note_json(&item("rss", "rss:x"), "K").is_none());
    }

    #[test]
    fn parses_write_responses() {
        let v = json!({
            "successful": {"0": {"key": "AAAA1111", "version": 5, "data": {}}},
            "success": {"0": "AAAA1111", "2": "CCCC3333"},
            "unchanged": {"3": "DDDD4444"},
            "failed": {"1": {"key": null, "code": 400, "message": "Invalid field 'x'"}, "9": {"message": "out of range"}}
        });
        let r = parse_write_response(&v, 5);
        assert_eq!(r.created, vec![(0, "AAAA1111".into()), (2, "CCCC3333".into()), (3, "DDDD4444".into())]);
        assert_eq!(
            r.failed,
            vec![(1, "Invalid field 'x' (400)".into()), (4, "Zotero did not report this item".into())]
        );
        assert_eq!(parse_write_response(&json!({}), 1).failed.len(), 1);
    }

    #[test]
    fn parses_keys_and_collections() {
        let ok = json!({"key": "k", "userID": 42, "username": "ada",
            "access": {"user": {"library": true, "files": true, "notes": true, "write": true}}});
        assert_eq!(parse_key_info(&ok).unwrap(), ZoteroAccount { user_id: 42, username: "ada".into() });
        let read_only = json!({"userID": 42, "access": {"user": {"library": true}}});
        assert!(parse_key_info(&read_only).unwrap_err().to_string().contains("write access"));
        assert!(parse_key_info(&json!({})).is_err());

        let cols = json!([
            {"key": "B", "data": {"key": "B", "name": "Hardware", "parentCollection": "A"}},
            {"key": "A", "data": {"key": "A", "name": "Reading", "parentCollection": false}},
            {"key": "C", "data": {"key": "C", "name": "archive", "parentCollection": false}},
        ]);
        let names: Vec<(String, String)> = parse_collections(&cols).into_iter().map(|c| (c.key, c.name)).collect();
        assert_eq!(
            names,
            vec![
                ("C".into(), "archive".into()),
                ("A".into(), "Reading".into()),
                ("B".into(), "Reading / Hardware".into())
            ]
        );
    }
}
