//! Following a paper or an author on OpenAlex: new works that cite a paper (`citations`),
//! new works by an author (`author`), and resolving papers and authors to OpenAlex ids.
//!
//! Both kinds share OpenAlex's per-kind lock and its optional API key, and map works
//! exactly like the `openalex` source, so their items dedupe and group with it.

use anyhow::{bail, Result};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_text, field, p_str, FieldExt};
use super::{openalex, FetchCtx};
use crate::models::{FieldKind, FollowAuthor, FollowPaper, FollowTargets, NewItem, SourceConfig, SourceInfo};

pub const CITATIONS: &str = "citations";
pub const AUTHOR: &str = "author";

const API: &str = "https://api.openalex.org";
/// Authors offered per paper and per name search.
pub const MAX_AUTHORS: usize = 10;

pub fn citations_info() -> SourceInfo {
    SourceInfo {
        kind: CITATIONS.into(),
        name: "New citations of a paper".into(),
        description: "New works that cite a paper you follow, from OpenAlex. Uses the OpenAlex API key if one is \
                      stored."
            .into(),
        category: "research".into(),
        uses_keywords: false,
        api_key: None,
        fields: vec![
            field("workId", "Paper", FieldKind::Text)
                .required()
                .placeholder("W2741809807, 10.1145/3292500.3330701 or arXiv:1706.03762")
                .help("The followed paper: its OpenAlex id, DOI or arXiv id."),
            field("title", "Paper title", FieldKind::Text)
                .help("Shown with the source and its items. Not used for the search."),
        ],
    }
}

pub fn author_info() -> SourceInfo {
    SourceInfo {
        kind: AUTHOR.into(),
        name: "New work by an author".into(),
        description: "New papers, preprints and other works by an author you follow, from OpenAlex. Uses the \
                      OpenAlex API key if one is stored."
            .into(),
        category: "research".into(),
        uses_keywords: false,
        api_key: None,
        fields: vec![
            field("authorId", "Author", FieldKind::Text)
                .required()
                .placeholder("A5023888391 or 0000-0002-1825-0097")
                .help("The followed author: their OpenAlex author id or ORCID."),
            field("name", "Author name", FieldKind::Text)
                .help("Shown with the source and its items. Not used for the search."),
        ],
    }
}

// ------------------------------------------------------------------ references

/// A paper as the user or an item names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkRef {
    /// OpenAlex work id, e.g. "W2741809807".
    OpenAlex(String),
    /// Lowercase bare DOI. arXiv ids become their DataCite DOI (10.48550/arxiv.<id>).
    Doi(String),
    /// PubMed id, digits only.
    Pmid(String),
    Title(String),
}

/// An author as the user names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorRef {
    /// OpenAlex author id, e.g. "A5023888391".
    OpenAlex(String),
    /// Bare ORCID, e.g. "0000-0002-1825-0097".
    Orcid(String),
}

static OPENALEX_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:openalex:|https?://(?:api\.)?openalex\.org/(?:(?:works|authors|people)/)?)?([wa]\d+)/?$")
        .expect("valid regex")
});
static ARXIV_NEW_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(?:arxiv:\s*)?(\d{4}\.\d{4,5})(?:v\d+)?$").expect("valid regex"));
static ARXIV_OLD_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)^(?:arxiv:\s*)?([a-z][a-z.-]*/\d{7})(?:v\d+)?$").expect("valid regex"));
static ORCID_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:orcid:\s*|https?://(?:www\.)?orcid\.org/)?(\d{4}-\d{4}-\d{4}-\d{3}[\dx])/?$")
        .expect("valid regex")
});

/// The OpenAlex id in `s` when it names one of the given entity ("W" works, "A" authors).
fn openalex_id(s: &str, prefix: char) -> Option<String> {
    let id = OPENALEX_RE.captures(s.trim())?.get(1)?.as_str().to_ascii_uppercase();
    id.starts_with(prefix).then_some(id)
}

static DOI_IN_LINK_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"10\.\d{4,9}/[^\s?#]+").expect("valid regex"));
static PMID_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(?:pmid:?\s*|pubmed:\s*|https?://(?:www\.)?(?:pubmed\.ncbi\.nlm\.nih\.gov|ncbi\.nlm\.nih\.gov/pubmed)/)(\d{1,9})/?$")
        .expect("valid regex")
});

/// What sites add after the DOI in a page's address: the part shown ("/full", ".pdf") and, on
/// bioRxiv and medRxiv, the version ("…523456v2").
fn trim_link_doi(doi: &str) -> &str {
    const TAILS: [&str; 12] = [
        "/full",
        "/abstract",
        "/pdf",
        "/epdf",
        "/html",
        "/meta",
        ".pdf",
        ".full",
        ".abstract",
        ".full-text",
        ".short",
        ".long",
    ];
    let mut d = doi.trim_end_matches('/');
    while let Some(shorter) = TAILS.iter().find_map(|t| d.strip_suffix(t)) {
        d = shorter.trim_end_matches('/');
    }
    if d.starts_with("10.1101/") {
        d = util::strip_arxiv_version(d);
    }
    d
}

/// The DOI a link to a publisher's page carries (".../doi/10.1145/..."), if any.
pub fn doi_in_link(link: &str) -> Option<String> {
    let link = link.trim();
    let web = link.starts_with("http://") || link.starts_with("https://");
    let doi = web.then(|| DOI_IN_LINK_RE.find(link).and_then(|m| util::normalize_doi(m.as_str()))).flatten()?;
    Some(trim_link_doi(&doi).to_string()).filter(|d| d.contains('/'))
}

/// The DataCite DOI arXiv gives a paper: "10.48550/arxiv.<id>".
pub fn arxiv_doi(id: &str) -> String {
    format!("10.48550/arxiv.{}", id.to_ascii_lowercase())
}

/// Reads a paper reference: an OpenAlex id or URL, a DOI or doi.org URL, an arXiv id or
/// arXiv URL, or else a title. Item ids such as "doi:…", "arxiv:…" and "openalex:…" work too.
pub fn parse_work_ref(input: &str) -> Option<WorkRef> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    // A copy's id carries its source kind ("doi:10.1/x@semantic_scholar").
    let copy = s.rsplit_once('@').filter(|(base, kind)| {
        base.contains(':')
            && !base.contains(char::is_whitespace)
            && kind.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    });
    let s = copy.map_or(s, |(base, _)| base);
    if let Some(id) = openalex_id(s, 'W') {
        return Some(WorkRef::OpenAlex(id));
    }
    if let Some(id) = util::arxiv_id_from_url(s) {
        return Some(WorkRef::Doi(arxiv_doi(&id)));
    }
    if let Some(c) = ARXIV_NEW_RE.captures(s).or_else(|| ARXIV_OLD_RE.captures(s)) {
        return Some(WorkRef::Doi(arxiv_doi(&c[1])));
    }
    if let Some(doi) = util::normalize_doi(s) {
        return Some(WorkRef::Doi(doi));
    }
    if let Some(c) = PMID_RE.captures(s) {
        return Some(WorkRef::Pmid(c[1].to_string()));
    }
    Some(WorkRef::Title(s.to_string()))
}

/// Reads an author reference: an OpenAlex author id or URL, or an ORCID (bare or as URL).
pub fn parse_author_ref(input: &str) -> Option<AuthorRef> {
    let s = input.trim();
    if let Some(id) = openalex_id(s, 'A') {
        return Some(AuthorRef::OpenAlex(id));
    }
    ORCID_RE.captures(s).map(|c| AuthorRef::Orcid(c[1].to_ascii_uppercase()))
}

/// The paper to resolve for an item: from its stable id, its links, or its title.
pub fn item_work_ref(external_id: &str, urls: &[&str], title: &str) -> Option<WorkRef> {
    let from_id = parse_work_ref(external_id).filter(|r| !matches!(r, WorkRef::Title(_)));
    from_id
        .or_else(|| urls.iter().find_map(|u| util::known_id_from_url(u).and_then(|id| parse_work_ref(&id))))
        .or_else(|| urls.iter().find_map(|u| openalex_id(u, 'W').map(WorkRef::OpenAlex)))
        .or_else(|| Some(clean_text(title)).filter(|t| !t.is_empty()).map(WorkRef::Title))
}

/// The followed id of a `citations` or `author` source, normalized ("W…", a DOI, "A…" or
/// an ORCID), so the same paper or author is never followed twice in one topic.
pub fn followed_key(kind: &str, params: &Value) -> Option<String> {
    match kind {
        CITATIONS => match parse_work_ref(&p_str(params, "workId"))? {
            WorkRef::OpenAlex(id) | WorkRef::Doi(id) => Some(id),
            WorkRef::Pmid(_) | WorkRef::Title(_) => None,
        },
        AUTHOR => match parse_author_ref(&p_str(params, "authorId"))? {
            AuthorRef::OpenAlex(id) | AuthorRef::Orcid(id) => Some(id),
        },
        _ => None,
    }
}

/// A new, enabled source following `id` (a paper or author id), labelled with `name`.
pub fn source_config(kind: &str, id: &str, name: &str) -> Result<SourceConfig> {
    let name = clean_text(name);
    let (params, label) = match kind {
        CITATIONS => {
            let Some(WorkRef::OpenAlex(id) | WorkRef::Doi(id)) = parse_work_ref(id) else {
                bail!("\"{id}\" is not an OpenAlex work id, DOI or arXiv id.");
            };
            (json!({ "workId": id, "title": name }), citations_label(&name))
        }
        AUTHOR => {
            let Some(AuthorRef::OpenAlex(id) | AuthorRef::Orcid(id)) = parse_author_ref(id) else {
                bail!("\"{id}\" is not an OpenAlex author id or ORCID.");
            };
            (json!({ "authorId": id, "name": name }), author_label(&name))
        }
        _ => bail!("\"{kind}\" is not a follow source."),
    };
    Ok(SourceConfig { id: uuid::Uuid::new_v4().to_string(), kind: kind.into(), enabled: true, label, params })
}

fn citations_label(title: &str) -> String {
    if title.is_empty() {
        "Citations".into()
    } else {
        format!("Citations of “{}”", util::truncate_chars(title, 60))
    }
}

fn author_label(name: &str) -> String {
    if name.is_empty() {
        "Author".into()
    } else {
        format!("New by {name}")
    }
}

// ------------------------------------------------------------------ fetch

pub async fn fetch_citations(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    fetch_citations_at(API, ctx, params).await
}

pub async fn fetch_author(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    fetch_author_at(API, ctx, params).await
}

async fn fetch_citations_at(base: &str, ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let raw = p_str(params, "workId");
    let id = match parse_work_ref(&raw) {
        Some(WorkRef::OpenAlex(id)) => id,
        Some(WorkRef::Doi(doi)) => match lookup_works(base, ctx, &format!("doi:{doi}"), 1).await?.into_iter().next() {
            Some(w) => w.short_id(),
            None => bail!("OpenAlex does not know the paper {doi}"),
        },
        _ => bail!("set the followed paper: its OpenAlex id, DOI or arXiv id"),
    };
    let title = p_str(params, "title");
    let items = works(base, ctx, &format!("cites:{id}")).await?;
    let label = if title.is_empty() { format!("Citations of {id}") } else { citations_label(&title) };
    (ctx.log)(format!("OpenAlex citations of {id}: {} results", items.len()));
    Ok(relabel(items, CITATIONS, &label))
}

async fn fetch_author_at(base: &str, ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let filter = match parse_author_ref(&p_str(params, "authorId")) {
        Some(AuthorRef::OpenAlex(id)) => format!("authorships.author.id:{id}"),
        Some(AuthorRef::Orcid(orcid)) => format!("authorships.author.orcid:https://orcid.org/{orcid}"),
        None => bail!("set the followed author: their OpenAlex author id or ORCID"),
    };
    let name = p_str(params, "name");
    let items = works(base, ctx, &filter).await?;
    let label = if name.is_empty() { "OpenAlex author".to_string() } else { author_label(&name) };
    (ctx.log)(format!("OpenAlex works by {}: {} results", if name.is_empty() { "author" } else { &name }, items.len()));
    Ok(relabel(items, AUTHOR, &label))
}

/// The query of a works listing: `filter` plus the look-back date, newest first.
pub fn works_query(ctx: &FetchCtx, filter: &str) -> Vec<(&'static str, String)> {
    let mut query = vec![
        ("filter", format!("{filter},from_publication_date:{}", ctx.since.format("%Y-%m-%d"))),
        ("sort", "publication_date:desc".to_string()),
        ("per-page", ctx.max_results.clamp(1, 200).to_string()),
    ];
    with_key(ctx, &mut query);
    query
}

fn with_key(ctx: &FetchCtx, query: &mut Vec<(&'static str, String)>) {
    if let Some(key) = util::api_key(ctx, "openalex") {
        query.push(("api_key", key.to_string()));
    }
}

async fn works(base: &str, ctx: &FetchCtx, filter: &str) -> Result<Vec<NewItem>> {
    let url = format!("{base}/works");
    let body = util::send_bytes("OpenAlex", util::get(ctx, &url).query(&works_query(ctx, filter))).await?;
    openalex::parse(&body)
}

fn relabel(mut items: Vec<NewItem>, kind: &str, label: &str) -> Vec<NewItem> {
    for i in &mut items {
        i.source_kind = kind.into();
        i.source_label = label.into();
    }
    items
}

// ------------------------------------------------------------------ resolving

#[derive(Deserialize, Default)]
#[serde(default)]
struct Page<T> {
    results: Vec<T>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct WorkMeta {
    id: String,
    display_name: Option<String>,
    publication_year: Option<i32>,
    authorships: Vec<Authorship>,
}

impl WorkMeta {
    fn short_id(&self) -> String {
        short_id(&self.id)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Authorship {
    author: AuthorMeta,
    institutions: Vec<Named>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct AuthorMeta {
    id: Option<String>,
    display_name: Option<String>,
    orcid: Option<String>,
    works_count: Option<u64>,
    last_known_institutions: Vec<Named>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Named {
    display_name: Option<String>,
}

fn short_id(url: &str) -> String {
    url.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()
}

fn bare_orcid(raw: Option<&str>) -> Option<String> {
    match parse_author_ref(raw?)? {
        AuthorRef::Orcid(o) => Some(o),
        AuthorRef::OpenAlex(_) => None,
    }
}

const WORK_FIELDS: &str = "id,display_name,publication_year,authorships";

async fn lookup_works(base: &str, ctx: &FetchCtx, filter: &str, per_page: u32) -> Result<Vec<WorkMeta>> {
    let mut query = vec![("filter", filter.to_string()), ("select", WORK_FIELDS.into())];
    query.push(("per-page", per_page.to_string()));
    with_key(ctx, &mut query);
    let url = format!("{base}/works");
    let body = util::send_bytes("OpenAlex", util::get(ctx, &url).query(&query)).await?;
    parse_page(&body)
}

fn parse_page<T: serde::de::DeserializeOwned + Default>(body: &[u8]) -> Result<Vec<T>> {
    let page: Page<Value> = util::parse_json("OpenAlex", body)?;
    Ok(page.results.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// Letters and digits only, lowercased, for comparing titles.
pub(super) fn title_key(s: &str) -> String {
    clean_text(s).chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Maps a work to what the follow menu offers: the paper and up to [`MAX_AUTHORS`] authors.
fn targets_of(work: WorkMeta) -> FollowTargets {
    let mut authors: Vec<FollowAuthor> = vec![];
    let work_id = work.short_id();
    for a in work.authorships {
        let id = a.author.id.as_deref().map(short_id).filter(|id| openalex_id(id, 'A').is_some());
        let name = clean_text(a.author.display_name.as_deref().unwrap_or_default());
        let (Some(id), false) = (id, name.is_empty()) else { continue };
        if authors.iter().any(|x| x.id == id) {
            continue;
        }
        let detail = a.institutions.into_iter().find_map(|i| i.display_name).map(|d| clean_text(&d));
        authors.push(FollowAuthor {
            id,
            name,
            orcid: bare_orcid(a.author.orcid.as_deref()),
            detail: detail.unwrap_or_default(),
            following: false,
        });
        if authors.len() == MAX_AUTHORS {
            break;
        }
    }
    let paper = FollowPaper {
        id: work_id,
        title: clean_text(work.display_name.as_deref().unwrap_or_default()),
        year: work.publication_year,
        following: false,
    };
    FollowTargets { paper: Some(paper).filter(|p| openalex_id(&p.id, 'W').is_some()), authors }
}

/// Finds the paper on OpenAlex with its authors. A title must match exactly (ignoring case,
/// spacing and punctuation), so a different paper is never followed by accident.
pub async fn resolve_paper(ctx: &FetchCtx, work: &WorkRef) -> Result<FollowTargets> {
    resolve_paper_at(API, ctx, work).await
}

async fn resolve_paper_at(base: &str, ctx: &FetchCtx, work: &WorkRef) -> Result<FollowTargets> {
    let found = match work {
        WorkRef::OpenAlex(id) => lookup_works(base, ctx, &format!("openalex:{id}"), 1).await?.into_iter().next(),
        WorkRef::Doi(doi) => lookup_works(base, ctx, &format!("doi:{doi}"), 1).await?.into_iter().next(),
        WorkRef::Pmid(id) => lookup_works(base, ctx, &format!("pmid:{id}"), 1).await?.into_iter().next(),
        WorkRef::Title(title) => {
            let want = title_key(title);
            if want.is_empty() {
                bail!("Enter a DOI, arXiv id, OpenAlex id or the paper's title.");
            }
            let clean = title.replace([',', '|', ':'], " ");
            let filter = format!("title.search:{}", clean.split_whitespace().collect::<Vec<_>>().join(" "));
            lookup_works(base, ctx, &filter, 10)
                .await?
                .into_iter()
                .find(|w| w.display_name.as_deref().map(title_key).is_some_and(|t| t == want))
        }
    };
    match found {
        Some(w) => Ok(targets_of(w)),
        None => bail!("OpenAlex has no paper matching {}.", describe(work)),
    }
}

fn describe(work: &WorkRef) -> String {
    match work {
        WorkRef::OpenAlex(id) => id.clone(),
        WorkRef::Doi(doi) => match doi.strip_prefix("10.48550/arxiv.") {
            Some(arxiv) => format!("arXiv:{arxiv}"),
            None => doi.clone(),
        },
        WorkRef::Pmid(id) => format!("PubMed id {id}"),
        WorkRef::Title(t) => format!("the title “{}”", util::truncate_chars(t, 80)),
    }
}

/// Authors matching a name (or one ORCID / OpenAlex id), most prolific first.
pub async fn search_authors(ctx: &FetchCtx, query: &str) -> Result<Vec<FollowAuthor>> {
    search_authors_at(API, ctx, query).await
}

const AUTHOR_FIELDS: &str = "id,display_name,orcid,works_count,last_known_institutions";

async fn search_authors_at(base: &str, ctx: &FetchCtx, query: &str) -> Result<Vec<FollowAuthor>> {
    let q = query.trim();
    if q.is_empty() {
        bail!("Enter an author's name or ORCID.");
    }
    let mut params = match parse_author_ref(q) {
        Some(AuthorRef::OpenAlex(id)) => vec![("filter", format!("openalex:{id}"))],
        Some(AuthorRef::Orcid(o)) => vec![("filter", format!("orcid:https://orcid.org/{o}"))],
        None => vec![("search", q.to_string())],
    };
    params.push(("select", AUTHOR_FIELDS.into()));
    params.push(("per-page", MAX_AUTHORS.to_string()));
    with_key(ctx, &mut params);
    let url = format!("{base}/authors");
    let body = util::send_bytes("OpenAlex", util::get(ctx, &url).query(&params)).await?;
    Ok(parse_authors(&body)?.into_iter().take(MAX_AUTHORS).collect())
}

fn parse_authors(body: &[u8]) -> Result<Vec<FollowAuthor>> {
    let list: Vec<AuthorMeta> = parse_page(body)?;
    Ok(list
        .into_iter()
        .filter_map(|a| {
            let id = short_id(a.id.as_deref()?);
            openalex_id(&id, 'A')?;
            let name = clean_text(a.display_name.as_deref().unwrap_or_default());
            if name.is_empty() {
                return None;
            }
            let institution = a.last_known_institutions.into_iter().find_map(|i| i.display_name);
            let works = a.works_count.map(|n| format!("{n} work{}", if n == 1 { "" } else { "s" }));
            let detail = [institution.map(|i| clean_text(&i)), works].into_iter().flatten().collect::<Vec<_>>();
            Some(FollowAuthor {
                id,
                name,
                orcid: bare_orcid(a.orcid.as_deref()),
                detail: detail.join(" · "),
                following: false,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use super::*;

    fn ctx(key: Option<&str>) -> FetchCtx {
        FetchCtx {
            http: reqwest::Client::new(),
            since: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("valid date"),
            max_results: 25,
            keywords: vec![],
            contact_email: None,
            api_keys: key.map(|k| HashMap::from([("openalex".to_string(), k.to_string())])).unwrap_or_default(),
            log: Arc::new(|_| {}),
        }
    }

    fn doi(s: &str) -> Option<WorkRef> {
        Some(WorkRef::Doi(s.into()))
    }

    #[test]
    fn parses_paper_references() {
        let w = Some(WorkRef::OpenAlex("W2741809807".into()));
        assert_eq!(parse_work_ref("W2741809807"), w);
        assert_eq!(parse_work_ref(" w2741809807 "), w);
        assert_eq!(parse_work_ref("https://openalex.org/W2741809807"), w);
        assert_eq!(parse_work_ref("https://api.openalex.org/works/W2741809807/"), w);
        assert_eq!(parse_work_ref("openalex:W2741809807"), w);
        assert_eq!(parse_work_ref("10.1145/ABC.123"), doi("10.1145/abc.123"));
        assert_eq!(parse_work_ref("doi:10.1145/abc.123"), doi("10.1145/abc.123"));
        assert_eq!(parse_work_ref("https://doi.org/10.1145/abc.123"), doi("10.1145/abc.123"));
        assert_eq!(parse_work_ref("arXiv:1706.03762v7"), doi("10.48550/arxiv.1706.03762"));
        assert_eq!(parse_work_ref("1706.03762"), doi("10.48550/arxiv.1706.03762"));
        assert_eq!(parse_work_ref("arxiv:2401.01234"), doi("10.48550/arxiv.2401.01234"));
        assert_eq!(parse_work_ref("https://arxiv.org/abs/1706.03762v2"), doi("10.48550/arxiv.1706.03762"));
        assert_eq!(parse_work_ref("https://arxiv.org/pdf/1706.03762.pdf"), doi("10.48550/arxiv.1706.03762"));
        assert_eq!(parse_work_ref("hep-th/9901001v1"), doi("10.48550/arxiv.hep-th/9901001"));
        assert_eq!(parse_work_ref("doi:10.1/x@semantic_scholar"), doi("10.1/x"));
        assert_eq!(
            parse_work_ref("Attention is all you need"),
            Some(WorkRef::Title("Attention is all you need".into()))
        );
        assert_eq!(parse_work_ref("   "), None);
        let pmid = Some(WorkRef::Pmid("38000002".into()));
        assert_eq!(parse_work_ref("PMID: 38000002"), pmid);
        assert_eq!(parse_work_ref("pubmed:38000002"), pmid);
        assert_eq!(parse_work_ref("https://pubmed.ncbi.nlm.nih.gov/38000002/"), pmid);
        assert_eq!(parse_work_ref("38000002"), Some(WorkRef::Title("38000002".into())));
        // A page's address carries more than the DOI.
        assert_eq!(doi_in_link("https://dl.acm.org/doi/pdf/10.1145/ABC.123?x=1").as_deref(), Some("10.1145/abc.123"));
        let biorxiv = Some("10.1101/2023.01.01.523456");
        assert_eq!(
            doi_in_link("https://www.biorxiv.org/content/10.1101/2023.01.01.523456v2.full.pdf").as_deref(),
            biorxiv
        );
        assert_eq!(doi_in_link("https://www.medrxiv.org/content/10.1101/2023.01.01.523456v1").as_deref(), biorxiv);
        assert_eq!(
            doi_in_link("https://www.frontiersin.org/articles/10.3389/fnins.2020.00001/full/").as_deref(),
            Some("10.3389/fnins.2020.00001")
        );
        // Elsewhere a "v1" is part of the DOI.
        assert_eq!(doi_in_link("https://x.org/10.21203/rs.3.rs-1/v1").as_deref(), Some("10.21203/rs.3.rs-1/v1"));
        assert_eq!(doi_in_link("10.1145/abc.123"), None);
        // An author id is not a paper.
        assert_eq!(parse_work_ref("A5023888391"), Some(WorkRef::Title("A5023888391".into())));
    }

    #[test]
    fn parses_author_references() {
        let a = Some(AuthorRef::OpenAlex("A5023888391".into()));
        assert_eq!(parse_author_ref("A5023888391"), a);
        assert_eq!(parse_author_ref("https://openalex.org/a5023888391"), a);
        assert_eq!(parse_author_ref("https://api.openalex.org/authors/A5023888391"), a);
        let o = Some(AuthorRef::Orcid("0000-0002-1825-009X".into()));
        assert_eq!(parse_author_ref("0000-0002-1825-009x"), o);
        assert_eq!(parse_author_ref("https://orcid.org/0000-0002-1825-009X"), o);
        assert_eq!(parse_author_ref("Grace Hopper"), None);
        assert_eq!(parse_author_ref("W2741809807"), None);
    }

    #[test]
    fn finds_the_paper_of_an_item() {
        assert_eq!(item_work_ref("arxiv:2401.01234", &[], "T"), doi("10.48550/arxiv.2401.01234"));
        assert_eq!(item_work_ref("doi:10.1/x", &[], "T"), doi("10.1/x"));
        assert_eq!(item_work_ref("openalex:W123", &[], "T"), Some(WorkRef::OpenAlex("W123".into())));
        assert_eq!(
            item_work_ref("hn:42", &["https://arxiv.org/abs/2401.01234v3"], "T"),
            doi("10.48550/arxiv.2401.01234")
        );
        assert_eq!(item_work_ref("pubmed:38000002", &["https://x.org"], "T"), Some(WorkRef::Pmid("38000002".into())));
        assert_eq!(item_work_ref("rss:1", &["https://doi.org/10.1/Y"], "T"), doi("10.1/y"));
        assert_eq!(item_work_ref("rss:1", &["https://openalex.org/W77"], "T"), Some(WorkRef::OpenAlex("W77".into())));
        assert_eq!(
            item_work_ref("rss:1", &["https://x.org"], " <i>A</i> title "),
            Some(WorkRef::Title("A title".into()))
        );
        assert_eq!(item_work_ref("rss:1", &[], ""), None);
    }

    #[test]
    fn source_configs_and_duplicate_keys() {
        let s =
            source_config(CITATIONS, "https://doi.org/10.48550/arXiv.1706.03762", "Attention is all you need").unwrap();
        assert_eq!(s.kind, "citations");
        assert!(s.enabled && !s.id.is_empty());
        assert_eq!(s.label, "Citations of “Attention is all you need”");
        assert_eq!(s.params["workId"], "10.48550/arxiv.1706.03762");
        // The same paper named another way has the same key.
        assert_eq!(
            followed_key(CITATIONS, &s.params),
            followed_key(CITATIONS, &json!({"workId": "arXiv:1706.03762v5"}))
        );
        assert_eq!(followed_key(CITATIONS, &json!({"workId": "w123"})).as_deref(), Some("W123"));
        assert_eq!(followed_key(CITATIONS, &json!({"workId": "some title"})), None);

        let a = source_config(AUTHOR, "https://openalex.org/A5023888391", "Grace Hopper").unwrap();
        assert_eq!(a.label, "New by Grace Hopper");
        assert_eq!(a.params, json!({"authorId": "A5023888391", "name": "Grace Hopper"}));
        assert_eq!(followed_key(AUTHOR, &json!({"authorId": "a5023888391"})).as_deref(), Some("A5023888391"));
        assert_eq!(followed_key("openalex", &a.params), None);

        assert!(source_config(CITATIONS, "a title", "x").is_err());
        assert!(source_config(AUTHOR, "Grace Hopper", "x").is_err());
        assert!(source_config("arxiv", "W1", "x").is_err());
    }

    #[test]
    fn builds_works_queries() {
        let q = works_query(&ctx(Some(" k ")), "cites:W123");
        assert_eq!(
            q,
            vec![
                ("filter", "cites:W123,from_publication_date:2024-01-01".to_string()),
                ("sort", "publication_date:desc".to_string()),
                ("per-page", "25".to_string()),
                ("api_key", "k".to_string()),
            ]
        );
        assert!(!works_query(&ctx(None), "x").iter().any(|(k, _)| *k == "api_key"));
    }

    const WORK: &str = r#"{"results":[{"id":"https://openalex.org/W2741809807","display_name":"Attention <i>is</i> all you need",
      "publication_year":2017,"authorships":[
        {"author":{"id":"https://openalex.org/A1000","display_name":"Ashish Vaswani","orcid":null},
         "institutions":[{"display_name":"Google"}]},
        {"author":{"id":"https://openalex.org/A1000","display_name":"Ashish Vaswani"}},
        {"author":{"id":null,"display_name":"Nobody"}},
        {"author":{"id":"https://openalex.org/A2000","display_name":"Noam Shazeer","orcid":"https://orcid.org/0000-0002-1825-0097"},
         "institutions":[]}
      ]}]}"#;

    #[test]
    fn maps_a_work_to_follow_targets() {
        let w: Vec<WorkMeta> = parse_page(WORK.as_bytes()).unwrap();
        let t = targets_of(w.into_iter().next().unwrap());
        let p = t.paper.unwrap();
        assert_eq!((p.id.as_str(), p.title.as_str(), p.year), ("W2741809807", "Attention is all you need", Some(2017)));
        assert_eq!(t.authors.len(), 2);
        assert_eq!(
            (t.authors[0].id.as_str(), t.authors[0].name.as_str(), t.authors[0].detail.as_str()),
            ("A1000", "Ashish Vaswani", "Google")
        );
        assert_eq!(t.authors[1].orcid.as_deref(), Some("0000-0002-1825-0097"));
    }

    #[test]
    fn caps_the_authors() {
        let many: Vec<Value> = (0..30)
            .map(|i| json!({"author": {"id": format!("https://openalex.org/A{}", 100 + i), "display_name": format!("Author {i}")}}))
            .collect();
        let body = json!({"results": [{"id": "https://openalex.org/W100", "display_name": "T", "authorships": many}]});
        let w: Vec<WorkMeta> = parse_page(body.to_string().as_bytes()).unwrap();
        assert_eq!(targets_of(w.into_iter().next().unwrap()).authors.len(), MAX_AUTHORS);
    }

    #[test]
    fn maps_author_search_results() {
        let body = r#"{"results":[
          {"id":"https://openalex.org/A1","display_name":"Grace Hopper","orcid":"https://orcid.org/0000-0002-1825-0097",
           "works_count":120,"last_known_institutions":[{"display_name":"Yale"}]},
          {"id":"https://openalex.org/A2","display_name":"G. Hopper","works_count":1,"last_known_institutions":[]},
          {"id":"https://openalex.org/A3","display_name":""},
          {"id":"bogus","display_name":"X"}
        ]}"#;
        let list = parse_authors(body.as_bytes()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].detail, "Yale · 120 works");
        assert_eq!(list[0].orcid.as_deref(), Some("0000-0002-1825-0097"));
        assert_eq!(list[1].detail, "1 work");
    }

    /// Serves canned JSON bodies, one per connection, and records each request line.
    async fn serve(bodies: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        tokio::spawn(async move {
            for body in bodies {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.expect("read");
                let request = String::from_utf8_lossy(&buf[..n]).lines().next().unwrap_or_default().to_string();
                log.lock().expect("lock").push(request);
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                sock.write_all(resp.as_bytes()).await.expect("write");
                sock.shutdown().await.ok();
            }
        });
        (base, seen)
    }

    const CITING: &str = r#"{"results":[{"id":"https://openalex.org/W5","doi":"https://doi.org/10.1/Citing",
      "title":"A citing work","publication_date":"2024-03-01","authorships":[{"author":{"display_name":"Ada"}}]}]}"#;

    #[tokio::test]
    async fn citations_resolve_a_doi_then_list_citing_works() {
        let (base, seen) = serve(vec![WORK.into(), CITING.into()]).await;
        let params = json!({"workId": "arXiv:1706.03762", "title": "Attention is all you need"});
        let items = fetch_citations_at(&base, &ctx(Some("key")), &params).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].external_id, "doi:10.1/citing");
        assert_eq!(items[0].source_kind, "citations");
        assert_eq!(items[0].source_label, "Citations of “Attention is all you need”");
        assert_eq!(items[0].authors, "Ada");
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("filter=doi%3A10.48550%2Farxiv.1706.03762"), "{}", seen[0]);
        assert!(seen[1].contains("filter=cites%3AW2741809807%2Cfrom_publication_date%3A2024-01-01"), "{}", seen[1]);
        assert!(seen[1].contains("api_key=key"), "{}", seen[1]);
    }

    #[tokio::test]
    async fn author_lists_works_by_id_or_orcid() {
        let (base, seen) = serve(vec![CITING.into(), CITING.into()]).await;
        assert!(fetch_author_at(&base, &ctx(None), &json!({"authorId": "Ada Lovelace"})).await.is_err());
        let items =
            fetch_author_at(&base, &ctx(None), &json!({"authorId": "A5023888391", "name": "Ada"})).await.unwrap();
        assert_eq!((items[0].source_kind.as_str(), items[0].source_label.as_str()), ("author", "New by Ada"));
        fetch_author_at(&base, &ctx(None), &json!({"authorId": "https://orcid.org/0000-0002-1825-0097"}))
            .await
            .unwrap();
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("filter=authorships.author.id%3AA5023888391%2C"), "{}", seen[0]);
        assert!(
            seen[1].contains("authorships.author.orcid%3Ahttps%3A%2F%2Forcid.org%2F0000-0002-1825-0097"),
            "{}",
            seen[1]
        );
    }

    #[tokio::test]
    async fn resolves_titles_only_on_an_exact_match() {
        let other =
            r#"{"results":[{"id":"https://openalex.org/W9999","display_name":"Attention is not all you need"}]}"#;
        let (base, seen) = serve(vec![other.into(), WORK.into()]).await;
        let title = WorkRef::Title("Attention: is all you need".into());
        let e = resolve_paper_at(&base, &ctx(None), &title).await.unwrap_err().to_string();
        assert!(e.contains("no paper matching the title"), "{e}");
        let t = resolve_paper_at(&base, &ctx(None), &title).await.unwrap();
        assert_eq!(t.paper.unwrap().id, "W2741809807");
        assert!(seen.lock().unwrap()[0].contains("filter=title.search%3AAttention+is+all+you+need"));
    }

    #[tokio::test]
    async fn searches_authors_by_name() {
        let body = r#"{"results":[{"id":"https://openalex.org/A1234","display_name":"Grace Hopper"}]}"#;
        let (base, seen) = serve(vec![body.into()]).await;
        let list = search_authors_at(&base, &ctx(None), " Grace Hopper ").await.unwrap();
        assert_eq!(list[0].id, "A1234");
        assert!(seen.lock().unwrap()[0].starts_with("GET /authors?search=Grace+Hopper&select="));
        assert!(search_authors_at(&base, &ctx(None), " ").await.is_err());
    }
}
