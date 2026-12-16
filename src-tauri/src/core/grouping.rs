//! Grouping the same work or story reported by several sources within one topic.
//!
//! A paper often arrives from arXiv, OpenAlex, Semantic Scholar and Crossref, and again as a
//! Hacker News, Reddit or feed item linking to it. The first item seen stays the primary; later
//! copies are linked to it (`duplicate_of`) instead of being shown, triaged or notified again.
//!
//! Signals, strongest first: the same DOI, the same arXiv id (version ignored), the same target
//! URL, the same normalized title. Matching is conservative: two items whose DOIs or arXiv ids
//! disagree are never linked, and the weaker signals (URL, title) never link two items of the
//! same source or titles too short to be distinctive.

use std::collections::HashMap;

use chrono::NaiveDate;

use crate::models::{ItemId, NewItem};
use crate::sources;

/// A title must have at least this many characters and words (after normalization) to be
/// matched on its own.
pub const MIN_TITLE_CHARS: usize = 20;
pub const MIN_TITLE_WORDS: usize = 3;
/// Items matched by title only must be published within this many days of each other
/// (when both dates are known), so recurring titles ("Weekly roundup ...") stay apart.
const TITLE_MAX_DAYS_APART: i64 = 365;

/// Why two items were linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Doi,
    Arxiv,
    Url,
    Title,
}

/// What grouping compares in an item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signature {
    /// Source kind and label: the weak signals never link two items of the same source.
    pub source: (String, String),
    pub dois: Vec<String>,
    pub arxiv: Vec<String>,
    pub urls: Vec<String>,
    pub title: Option<String>,
    pub published: Option<NaiveDate>,
}

/// Lowercase alphanumeric words separated by single spaces. A leading "[R]"-style tag and a
/// trailing "[pdf]" / "(pdf)" marker, common on forums, are dropped first.
pub fn normalize_title(title: &str) -> String {
    let mut t = title.trim();
    while let Some(rest) = t.strip_prefix('[') {
        match rest.find(']') {
            Some(end) if end <= 12 => t = rest[end + 1..].trim_start(),
            _ => break,
        }
    }
    let lower = t.to_lowercase();
    let mut t = lower.trim_end();
    for marker in ["[pdf]", "(pdf)"] {
        if let Some(rest) = t.strip_suffix(marker) {
            t = rest.trim_end();
        }
    }
    let mut out = String::with_capacity(t.len());
    let mut space = false;
    for ch in t.chars() {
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
    out
}

/// The normalized title when it is distinctive enough to match on.
pub fn title_signal(title: &str) -> Option<String> {
    let t = normalize_title(title);
    (t.chars().count() >= MIN_TITLE_CHARS && t.split(' ').count() >= MIN_TITLE_WORDS).then_some(t)
}

/// A URL reduced for comparison: no scheme, "www." or fragment, lowercase host, no trailing
/// slash, tracking parameters removed. None for non-web URLs and bare site roots, which say
/// nothing about a specific story.
pub fn normalize_url(raw: &str) -> Option<String> {
    let u = url::Url::parse(raw.trim()).ok()?;
    if !matches!(u.scheme(), "http" | "https") {
        return None;
    }
    let host = u.host_str()?.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let path = u.path().trim_end_matches('/');
    let query: Vec<String> = u
        .query_pairs()
        .filter(|(k, _)| {
            let k = k.to_ascii_lowercase();
            !k.starts_with("utm_") && !matches!(k.as_str(), "ref" | "fbclid" | "gclid" | "mc_cid" | "mc_eid")
        })
        .map(|(k, v)| if v.is_empty() { k.into_owned() } else { format!("{k}={v}") })
        .collect();
    if path.is_empty() && query.is_empty() {
        return None;
    }
    let mut out = format!("{host}{path}");
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query.join("&"));
    }
    Some(out)
}

/// An external id ("doi:…", "arxiv:…") as a strong id, lowercase and without arXiv version.
fn strong_id(id: &str) -> Option<(Signal, String)> {
    if let Some(d) = id.strip_prefix("doi:") {
        return Some((Signal::Doi, d.trim().to_lowercase())).filter(|(_, d)| !d.is_empty());
    }
    let a = id.strip_prefix("arxiv:")?.trim().to_lowercase();
    let a = strip_version(&a).to_string();
    (!a.is_empty()).then_some((Signal::Arxiv, a))
}

fn strip_version(id: &str) -> &str {
    match id.rfind('v') {
        Some(pos) if pos > 0 && pos + 1 < id.len() && id[pos + 1..].chars().all(|c| c.is_ascii_digit()) => &id[..pos],
        _ => id,
    }
}

/// The external URL a Reddit post links to (the source writes it as a last "Link: …" line).
fn reddit_link(abstract_text: &str) -> Option<&str> {
    abstract_text.lines().rev().find_map(|l| l.strip_prefix("Link: ")).map(str::trim).filter(|l| !l.is_empty())
}

/// Copies whose external id was already taken in the topic are stored as "<id>@<kind>".
pub fn copy_external_id(external_id: &str, source_kind: &str) -> String {
    format!("{external_id}@{source_kind}")
}

fn base_external_id<'a>(external_id: &'a str, source_kind: &str) -> &'a str {
    external_id.strip_suffix(&format!("@{source_kind}")).unwrap_or(external_id)
}

/// Where to read a copy: the Hacker News discussion rather than the article it links, else its URL.
pub fn copy_link(source_kind: &str, external_id: &str, url: &str) -> String {
    match base_external_id(external_id, source_kind).strip_prefix("hn:") {
        Some(id) if source_kind == "hackernews" => format!("https://news.ycombinator.com/item?id={id}"),
        _ => url.to_string(),
    }
}

/// Short facts shown next to a copy: points and comments for Hacker News stories.
pub fn copy_note(source_kind: &str, abstract_text: &str) -> String {
    if source_kind != "hackernews" {
        return String::new();
    }
    abstract_text
        .lines()
        .rev()
        .find(|l| l.contains(" points · "))
        .map(|l| l.split(" · Discussion:").next().unwrap_or_default().trim().to_string())
        .unwrap_or_default()
}

fn push_unique(v: &mut Vec<String>, s: String) {
    if !v.contains(&s) {
        v.push(s);
    }
}

pub fn signature(n: &NewItem) -> Signature {
    let mut sig = Signature {
        source: (n.source_kind.clone(), n.source_label.clone()),
        title: title_signal(&n.title),
        published: n.published.as_deref().and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()),
        ..Default::default()
    };
    fn add_id(sig: &mut Signature, id: &str) {
        match strong_id(id) {
            Some((Signal::Doi, d)) => push_unique(&mut sig.dois, d),
            Some((_, a)) => push_unique(&mut sig.arxiv, a),
            None => {}
        }
    }
    add_id(&mut sig, base_external_id(n.external_id.trim(), &n.source_kind));
    let link = if n.source_kind == "reddit" { reddit_link(&n.abstract_text) } else { None };
    for u in [Some(n.url.as_str()), n.pdf_url.as_deref(), link].into_iter().flatten() {
        match sources::known_id_from_url(u) {
            Some(id) => add_id(&mut sig, &id),
            None => {
                if let Some(norm) = normalize_url(u) {
                    push_unique(&mut sig.urls, norm);
                }
            }
        }
    }
    sig
}

fn disjoint(a: &[String], b: &[String]) -> bool {
    !a.is_empty() && !b.is_empty() && !a.iter().any(|x| b.contains(x))
}

fn shares(a: &[String], b: &[String]) -> bool {
    a.iter().any(|x| b.contains(x))
}

/// Do two items report the same work or story? Returns the strongest signal that links them.
pub fn same_work(a: &Signature, b: &Signature) -> Option<Signal> {
    // Different DOIs or arXiv ids mean different works (or versions): never link.
    if disjoint(&a.dois, &b.dois) || disjoint(&a.arxiv, &b.arxiv) {
        return None;
    }
    if shares(&a.dois, &b.dois) {
        return Some(Signal::Doi);
    }
    if shares(&a.arxiv, &b.arxiv) {
        return Some(Signal::Arxiv);
    }
    if a.source == b.source {
        return None;
    }
    if shares(&a.urls, &b.urls) {
        return Some(Signal::Url);
    }
    let close_in_time = match (a.published, b.published) {
        (Some(x), Some(y)) => (x - y).num_days().abs() <= TITLE_MAX_DAYS_APART,
        _ => true,
    };
    match (&a.title, &b.title) {
        (Some(x), Some(y)) if x == y && close_in_time => Some(Signal::Title),
        _ => None,
    }
}

fn keys(sig: &Signature) -> Vec<String> {
    let mut k: Vec<String> = vec![];
    k.extend(sig.dois.iter().map(|d| format!("doi:{d}")));
    k.extend(sig.arxiv.iter().map(|a| format!("arxiv:{a}")));
    k.extend(sig.urls.iter().map(|u| format!("url:{u}")));
    k.extend(sig.title.iter().map(|t| format!("title:{t}")));
    k
}

/// The items of one topic, indexed for finding the primary of an incoming item.
#[derive(Default)]
pub struct GroupIndex {
    members: Vec<(ItemId, Signature)>,
    primaries: HashMap<ItemId, usize>,
    by_key: HashMap<String, Vec<usize>>,
}

impl GroupIndex {
    /// Adds an item; `primary` is the item itself for a primary, else the item it is a copy of.
    pub fn add(&mut self, id: ItemId, primary: ItemId, sig: Signature) {
        let idx = self.members.len();
        for k in keys(&sig) {
            self.by_key.entry(k).or_default().push(idx);
        }
        if id == primary {
            self.primaries.insert(id, idx);
        }
        self.members.push((primary, sig));
    }

    /// The primary this item belongs to, if any. Candidates are tried strongest key first; the
    /// item must match the member that shares the key and must not contradict the primary.
    pub fn find(&self, sig: &Signature) -> Option<(ItemId, Signal)> {
        for k in keys(sig) {
            for &idx in self.by_key.get(&k).into_iter().flatten() {
                let (primary, member) = &self.members[idx];
                let Some(signal) = same_work(sig, member) else { continue };
                let agrees = match self.primaries.get(primary) {
                    Some(&p) => {
                        !disjoint(&sig.dois, &self.members[p].1.dois) && !disjoint(&sig.arxiv, &self.members[p].1.arxiv)
                    }
                    None => true,
                };
                if agrees {
                    return Some((*primary, signal));
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: &str, label: &str, ext: &str, title: &str, url: &str, pdf: Option<&str>) -> NewItem {
        NewItem {
            external_id: ext.into(),
            source_kind: kind.into(),
            source_label: label.into(),
            title: title.into(),
            url: url.into(),
            pdf_url: pdf.map(str::to_string),
            published: Some("2026-03-01".into()),
            ..Default::default()
        }
    }

    fn arxiv(id: &str, title: &str) -> NewItem {
        item(
            "arxiv",
            "arXiv",
            &format!("arxiv:{id}"),
            title,
            &format!("https://arxiv.org/abs/{id}"),
            Some(&format!("https://arxiv.org/pdf/{id}")),
        )
    }

    fn hn(id: &str, title: &str, url: &str) -> NewItem {
        item("hackernews", "Hacker News", &format!("hn:{id}"), title, url, None)
    }

    fn link(a: &NewItem, b: &NewItem) -> Option<Signal> {
        same_work(&signature(a), &signature(b))
    }

    const TITLE: &str = "Scaling Laws for Sparse Mixture-of-Experts Accelerators";

    #[test]
    fn titles_normalize() {
        assert_eq!(normalize_title("  Fast  RISC-V: Vectors! "), "fast risc v vectors");
        assert_eq!(normalize_title("[R] Sparse MoE, revisited [pdf]"), "sparse moe revisited");
        assert_eq!(normalize_title("Über-Caches (PDF)"), "über caches");
        assert_eq!(
            normalize_title("[a very long bracket that is not a tag] x"),
            "a very long bracket that is not a tag x"
        );
        assert_eq!(title_signal("New CPU released today"), Some("new cpu released today".into()));
        assert_eq!(title_signal("Weekly news"), None);
        assert_eq!(title_signal("Supercalifragilistic expialidocious"), None); // two words
    }

    #[test]
    fn urls_normalize() {
        let n = |u: &str| normalize_url(u);
        assert_eq!(n("https://www.Example.com/post/1/"), Some("example.com/post/1".into()));
        assert_eq!(n("http://example.com/post/1#comments"), n("https://example.com/post/1"));
        assert_eq!(n("https://example.com/a?utm_source=hn&id=3&ref=x"), Some("example.com/a?id=3".into()));
        assert_eq!(n("https://news.ycombinator.com/item?id=1"), Some("news.ycombinator.com/item?id=1".into()));
        assert_eq!(n("https://example.com/"), None);
        assert_eq!(n("ftp://example.com/file"), None);
        assert_eq!(n("not a url"), None);
    }

    #[test]
    fn signature_collects_ids_from_ids_and_links() {
        let s = signature(&arxiv("2403.01234v2", TITLE));
        assert_eq!(s.arxiv, vec!["2403.01234".to_string()]);
        assert!(s.urls.is_empty() && s.dois.is_empty());

        let d = signature(&item("crossref", "Crossref", "doi:10.1145/ABC", TITLE, "https://doi.org/10.1145/abc", None));
        assert_eq!(d.dois, vec!["10.1145/abc".to_string()]);

        let mut r = item("reddit", "r/ml", "reddit:t3_x", TITLE, "https://www.reddit.com/r/ml/comments/x/", None);
        r.abstract_text = "Nice.\n\nLink: https://blog.example.com/moe".into();
        let r = signature(&r);
        assert!(r.urls.contains(&"blog.example.com/moe".to_string()));

        let copy = item("semantic_scholar", "Semantic Scholar", "arxiv:2403.01234@semantic_scholar", TITLE, "", None);
        assert_eq!(signature(&copy).arxiv, vec!["2403.01234".to_string()]);
    }

    #[test]
    fn papers_link_by_doi_and_arxiv_version_ignored() {
        let a = item("openalex", "OpenAlex", "doi:10.1/x", "One", "https://doi.org/10.1/x", None);
        let b = item("crossref", "Crossref", "doi:10.1/X", "Two", "https://publisher.example/x", None);
        assert_eq!(link(&a, &b), Some(Signal::Doi));

        let v1 = arxiv("2403.01234v1", "A");
        let v3 = arxiv("2403.01234v3", "B");
        assert_eq!(link(&v1, &v3), Some(Signal::Arxiv));
        // Semantic Scholar with a journal DOI and an arXiv PDF link
        let s2 = item(
            "semantic_scholar",
            "Semantic Scholar",
            "doi:10.9/j",
            TITLE,
            "https://www.semanticscholar.org/paper/abc",
            Some("https://arxiv.org/pdf/2403.01234v2.pdf"),
        );
        assert_eq!(link(&v1, &s2), Some(Signal::Arxiv));
    }

    #[test]
    fn link_items_match_their_target() {
        let paper = arxiv("2403.01234", TITLE);
        // HN links the PDF with a version and a different title
        assert_eq!(
            link(&hn("1", "Sparse MoE chips", "https://arxiv.org/pdf/2403.01234v2"), &paper),
            Some(Signal::Arxiv)
        );
        // a blog post and an HN story linking it
        let blog =
            item("rss", "Some Blog", "rss:https://blog.example.com/moe", "Post", "https://blog.example.com/moe/", None);
        assert_eq!(link(&hn("2", "Something", "http://www.blog.example.com/moe"), &blog), Some(Signal::Url));
        // DOI landing page
        let doi = item("crossref", "Crossref", "doi:10.1/x", "Paper", "https://doi.org/10.1/x", None);
        assert_eq!(link(&hn("3", "Story", "https://doi.org/10.1/X"), &doi), Some(Signal::Doi));
    }

    #[test]
    fn titles_link_across_sources_only() {
        let paper = arxiv("2403.01234", TITLE);
        let news = item(
            "google_news",
            "The Register",
            "gnews:1",
            &format!("{TITLE} [pdf]"),
            "https://news.google.com/a",
            None,
        );
        assert_eq!(link(&paper, &news), Some(Signal::Title));
        // same source, same title: a recurring post, not a copy
        let a = item("rss", "Blog", "rss:a", "Weekly hardware news roundup", "https://blog.example.com/a", None);
        let b = item("rss", "Blog", "rss:b", "Weekly hardware news roundup", "https://blog.example.com/b", None);
        assert_eq!(link(&a, &b), None);
        // titles far apart in time
        let mut old = news.clone();
        old.published = Some("2023-01-01".into());
        assert_eq!(link(&paper, &old), None);
    }

    #[test]
    fn conservative_negatives() {
        // different papers with similar titles
        let a = arxiv("2403.01234", TITLE);
        let b = arxiv("2403.09999", "Scaling Laws for Sparse Mixture-of-Experts Accelerators II");
        assert_eq!(link(&a, &b), None);
        // identical titles but different arXiv ids
        assert_eq!(link(&a, &arxiv("2401.00001", TITLE)), None);
        // identical titles but different DOIs
        let d1 = item("crossref", "Crossref", "doi:10.1/a", TITLE, "", None);
        let d2 = item("openalex", "OpenAlex", "doi:10.1/b", TITLE, "", None);
        assert_eq!(link(&d1, &d2), None);
        // short generic titles
        assert_eq!(
            link(&hn("1", "Show HN: Ember", "https://a.example/x"), &hn("2", "Show HN: Ember", "https://b.example/y")),
            None
        );
        let g = item("google_news", "Reuters", "gnews:1", "Chip news today", "https://news.google.com/a", None);
        let r = item("rss", "Blog", "rss:x", "Chip news today", "https://blog.example.com/x", None);
        assert_eq!(link(&g, &r), None);
        // links to the same site root say nothing
        assert_eq!(link(&hn("1", "Alpha", "https://example.com/"), &hn("2", "Beta", "https://example.com")), None);
    }

    #[test]
    fn copies_link_to_discussions() {
        assert_eq!(
            copy_link("hackernews", "hn:42", "https://arxiv.org/abs/1"),
            "https://news.ycombinator.com/item?id=42"
        );
        assert_eq!(copy_link("reddit", "reddit:t3_x", "https://reddit.com/r/x/1"), "https://reddit.com/r/x/1");
        let abs = "Text.\n\n120 points · 45 comments · Discussion: https://news.ycombinator.com/item?id=42";
        assert_eq!(copy_note("hackernews", abs), "120 points · 45 comments");
        assert_eq!(copy_note("reddit", abs), "");
    }

    #[test]
    fn index_finds_primary_through_copies() {
        let mut idx = GroupIndex::default();
        let paper = arxiv("2403.01234", TITLE);
        idx.add(1, 1, signature(&paper));
        // an HN story about the same paper, linked through its PDF link
        let story = hn("9", "MoE accelerators scale", "https://arxiv.org/abs/2403.01234");
        assert_eq!(idx.find(&signature(&story)), Some((1, Signal::Arxiv)));
        // a copy linked by title, then a Reddit post linking the same blog as that copy
        let blog = item("rss", "Blog", "rss:https://blog.example.com/moe", TITLE, "https://blog.example.com/moe", None);
        assert_eq!(idx.find(&signature(&blog)), Some((1, Signal::Title)));
        idx.add(2, 1, signature(&blog));
        let mut post =
            item("reddit", "r/hw", "reddit:t3_1", "Interesting", "https://www.reddit.com/r/hw/comments/1/", None);
        post.abstract_text = "Link: https://blog.example.com/moe".into();
        assert_eq!(idx.find(&signature(&post)), Some((1, Signal::Url)));
        // a post linking the blog but naming another arXiv paper contradicts the primary
        post.pdf_url = Some("https://arxiv.org/pdf/2401.00001".into());
        assert_eq!(idx.find(&signature(&post)), None);
        assert_eq!(idx.find(&signature(&arxiv("2401.00001", "Unrelated work on caches and memory"))), None);
    }
}
