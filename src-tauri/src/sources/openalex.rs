//! OpenAlex works search (api.openalex.org), plus the work lookups behind "Find a paper":
//! relevance search, lookup by id or DOI, and works citing given works.

use std::collections::BTreeMap;

use anyhow::{bail, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use super::util::{self, clean_abstract, clean_text, field, join_authors, normalize_doi, p_bool, p_str, FieldExt};
use super::FetchCtx;
use crate::models::{FieldKind, NewItem, SourceInfo};

const API: &str = "https://api.openalex.org/works";

pub fn info() -> SourceInfo {
    SourceInfo {
        kind: "openalex".into(),
        name: "OpenAlex".into(),
        description: "Over 250 million scholarly works (journals, conferences, preprints, books) \
                      searched by title, abstract and full text."
            .into(),
        category: "research".into(),
        uses_keywords: true,
        api_key: util::key_info(
            "Optional. Without a key OpenAlex gives your whole network $0.10 of requests a day (about 100 \
             searches or 1,000 lookups) and 10 requests per second; a free key gives you $1 a day and 30 per \
             second. Create one under Settings → API key on openalex.org.",
            "https://help.openalex.org/api/authentication/",
        ),
        fields: vec![
            util::query_field(
                "\"solid-state battery\" AND (electrolyte OR anode)",
                "Leave empty to search for any of the topic keywords. Supports AND, OR, NOT and \"quoted phrases\".",
            ),
            field("openAccessOnly", "Open access only", FieldKind::Bool)
                .help("Only works with a free full text, so they can be downloaded and analyzed in depth.")
                .default_value(json!(false)),
            field("workType", "Work type", FieldKind::Select)
                .help("Restrict results to one kind of work.")
                .default_value(json!(""))
                .options(&[
                    ("", "Any"),
                    ("article", "Articles"),
                    ("preprint", "Preprints"),
                    ("review", "Reviews"),
                    ("book-chapter", "Book chapters"),
                    ("dissertation", "Dissertations"),
                    ("dataset", "Datasets"),
                ]),
        ],
    }
}

pub async fn fetch(ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let search = util::query_or_keywords(params, "query", ctx, util::quoted_or)?;
    let mut filter = format!("from_publication_date:{}", ctx.since.format("%Y-%m-%d"));
    if p_bool(params, "openAccessOnly", false) {
        filter.push_str(",is_oa:true");
    }
    let work_type = p_str(params, "workType");
    if !work_type.is_empty() {
        filter.push_str(&format!(",type:{work_type}"));
    }
    let per_page = ctx.max_results.clamp(1, 200).to_string();
    let mut query = vec![
        ("search", search),
        ("filter", filter),
        ("sort", "publication_date:desc".to_string()),
        ("per-page", per_page),
    ];
    if let Some(key) = util::api_key(ctx, "openalex") {
        query.push(("api_key", key.to_string()));
    }
    let body = util::send_bytes("OpenAlex", util::get(ctx, API).query(&query)).await?;
    let items = parse(&body)?;
    (ctx.log)(format!("OpenAlex: {} results", items.len()));
    Ok(items)
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Response {
    /// Kept as raw values so one malformed work does not fail the whole page.
    results: Vec<Value>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Work {
    id: String,
    doi: Option<String>,
    title: Option<String>,
    display_name: Option<String>,
    publication_year: Option<i32>,
    publication_date: Option<String>,
    authorships: Vec<Authorship>,
    abstract_inverted_index: Option<BTreeMap<String, Vec<usize>>>,
    primary_location: Option<Location>,
    best_oa_location: Option<Location>,
    open_access: Option<OpenAccess>,
    cited_by_count: Option<u32>,
    referenced_works: Vec<String>,
    keywords: Vec<Concept>,
    topics: Vec<Concept>,
}

/// A keyword or topic OpenAlex assigned to a work.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Concept {
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Authorship {
    author: Author,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Author {
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Location {
    landing_page_url: Option<String>,
    pdf_url: Option<String>,
    source: Option<Source>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Source {
    display_name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OpenAccess {
    oa_url: Option<String>,
}

/// Rebuilds the plain abstract from OpenAlex's inverted index (word -> positions).
fn abstract_from_index(index: &BTreeMap<String, Vec<usize>>) -> String {
    let mut words: Vec<(usize, &str)> =
        index.iter().flat_map(|(w, positions)| positions.iter().map(move |&p| (p, w.as_str()))).collect();
    words.sort_unstable_by_key(|(p, _)| *p);
    words.into_iter().map(|(_, w)| w).collect::<Vec<_>>().join(" ")
}

/// A work with the metadata beyond its item: citation count, references, keywords.
#[derive(Debug, Clone, Default)]
pub struct WorkRecord {
    pub item: NewItem,
    /// Short OpenAlex id, e.g. "W2741809807".
    pub openalex_id: String,
    pub year: Option<i32>,
    pub cited_by_count: u32,
    /// Short OpenAlex ids of the works this one cites.
    pub referenced_works: Vec<String>,
    /// OpenAlex keywords, then topics, without duplicates.
    pub keywords: Vec<String>,
}

fn short_id(url: &str) -> String {
    url.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()
}

fn record(w: Work) -> Option<WorkRecord> {
    let title = clean_text(w.title.as_deref().or(w.display_name.as_deref()).unwrap_or_default());
    if title.is_empty() {
        return None;
    }
    let doi = w.doi.as_deref().and_then(normalize_doi);
    let openalex_id = short_id(&w.id);
    let external_id = match &doi {
        Some(d) => util::doi_external_id(d),
        None if !openalex_id.is_empty() => format!("openalex:{openalex_id}"),
        None => return None,
    };
    let best = w.best_oa_location.unwrap_or_default();
    let primary = w.primary_location.unwrap_or_default();
    let url = doi
        .as_ref()
        .map(|d| format!("https://doi.org/{d}"))
        .or_else(|| best.landing_page_url.clone())
        .or_else(|| primary.landing_page_url.clone())
        .unwrap_or_else(|| w.id.clone());
    let pdf_url = best.pdf_url.clone().or_else(|| w.open_access.and_then(|o| o.oa_url)).filter(|u| !u.is_empty());
    let venue = primary.source.and_then(|s| s.display_name).map(|v| clean_text(&v)).unwrap_or_default();
    let published = w.publication_date.as_deref().and_then(util::parse_date);
    let year = w.publication_year.or_else(|| published.as_deref().and_then(|p| p.get(..4)?.parse().ok()));
    let mut keywords: Vec<String> = vec![];
    for k in w.keywords.into_iter().chain(w.topics).filter_map(|c| c.display_name) {
        let k = clean_text(&k);
        if !k.is_empty() && !keywords.iter().any(|x| x.eq_ignore_ascii_case(&k)) {
            keywords.push(k);
        }
    }
    let item = NewItem {
        external_id,
        source_kind: "openalex".into(),
        source_label: "OpenAlex".into(),
        title,
        authors: join_authors(w.authorships.into_iter().filter_map(|a| a.author.display_name), 20),
        abstract_text: w
            .abstract_inverted_index
            .as_ref()
            .map(abstract_from_index)
            .map(|a| clean_abstract(&a))
            .unwrap_or_default(),
        venue,
        url,
        pdf_url,
        published,
    };
    Some(WorkRecord {
        item,
        openalex_id,
        year,
        cited_by_count: w.cited_by_count.unwrap_or(0),
        referenced_works: w.referenced_works.iter().map(|r| short_id(r)).filter(|r| !r.is_empty()).collect(),
        keywords,
    })
}

/// Every well-formed work of a works page, in the order OpenAlex sent them.
pub fn parse_works(body: &[u8]) -> Result<Vec<WorkRecord>> {
    let resp: Response = util::parse_json("OpenAlex", body)?;
    Ok(resp.results.into_iter().filter_map(|v| serde_json::from_value::<Work>(v).ok()).filter_map(record).collect())
}

pub fn parse(body: &[u8]) -> Result<Vec<NewItem>> {
    Ok(parse_works(body)?.into_iter().map(|w| w.item).collect())
}

// ------------------------------------------------------------------ lookups

/// The work fields Scout reads, so lookups do not download whole records.
pub const SELECT: &str = "id,doi,title,display_name,publication_year,publication_date,authorships,\
     abstract_inverted_index,primary_location,best_oa_location,open_access,cited_by_count,referenced_works,\
     keywords,topics";
/// Values OpenAlex accepts in one OR filter ("openalex:W1|W2|…"); also the page size used.
pub const IDS_PER_REQUEST: usize = 100;

/// Query of a works listing with the selected fields, the page size and the API key.
fn list_query(ctx: &FetchCtx, mut query: Vec<(&'static str, String)>, per_page: usize) -> Vec<(&'static str, String)> {
    query.push(("select", SELECT.into()));
    query.push(("per-page", per_page.clamp(1, IDS_PER_REQUEST).to_string()));
    if let Some(key) = util::api_key(ctx, "openalex") {
        query.push(("api_key", key.to_string()));
    }
    query
}

async fn list(base: &str, ctx: &FetchCtx, query: Vec<(&'static str, String)>) -> Result<Vec<WorkRecord>> {
    let body = util::send_bytes("OpenAlex", util::get(ctx, base).query(&query)).await?;
    parse_works(&body)
}

/// Works matching `query` in title, abstract or full text, most relevant first: the `page`th
/// (from 1) group of `n`.
pub async fn search_works(ctx: &FetchCtx, query: &str, n: usize, page: u32) -> Result<Vec<WorkRecord>> {
    search_works_at(API, ctx, query, n, page).await
}

async fn search_works_at(base: &str, ctx: &FetchCtx, query: &str, n: usize, page: u32) -> Result<Vec<WorkRecord>> {
    let q = query.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() {
        bail!("Enter a DOI, arXiv id, OpenAlex id or words from the title.");
    }
    let mut query = vec![("search", q)];
    if page > 1 {
        query.push(("page", page.to_string()));
    }
    list(base, ctx, list_query(ctx, query, n)).await
}

/// A value fits in an OR filter when it has none of the filter's separators.
fn filter_value(v: &str) -> Option<&str> {
    let v = v.trim();
    (!v.is_empty() && !v.contains([',', '|', '&'])).then_some(v)
}

/// Works whose `field` is one of `values`, in batches of [`IDS_PER_REQUEST`].
async fn by_values(base: &str, ctx: &FetchCtx, field: &str, values: &[String]) -> Result<Vec<WorkRecord>> {
    let values: Vec<&str> = values.iter().filter_map(|v| filter_value(v)).collect();
    let mut out = vec![];
    for chunk in values.chunks(IDS_PER_REQUEST) {
        let query = list_query(ctx, vec![("filter", format!("{field}:{}", chunk.join("|")))], chunk.len());
        out.extend(list(base, ctx, query).await?);
    }
    Ok(out)
}

/// Works by short OpenAlex id ("W…"). Unknown ids are left out.
pub async fn get_works(ctx: &FetchCtx, ids: &[String]) -> Result<Vec<WorkRecord>> {
    by_values(API, ctx, "openalex", ids).await
}

/// Works by bare DOI ("10.1/x"; arXiv ids as 10.48550/arxiv.<id>). Unknown DOIs are left out.
pub async fn works_by_dois(ctx: &FetchCtx, dois: &[String]) -> Result<Vec<WorkRecord>> {
    by_values(API, ctx, "doi", dois).await
}

/// One work by short OpenAlex id ("W…") or bare DOI, or None when OpenAlex does not know it.
pub async fn get_work(ctx: &FetchCtx, id: &str) -> Result<Option<WorkRecord>> {
    get_work_at(API, ctx, id).await
}

async fn get_work_at(base: &str, ctx: &FetchCtx, id: &str) -> Result<Option<WorkRecord>> {
    let id = id.trim();
    // A DOI starts with "10.", a PubMed id is digits only, an OpenAlex id starts with a letter.
    let field = match id {
        _ if id.starts_with("10.") => "doi",
        _ if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) => "pmid",
        _ => "openalex",
    };
    Ok(by_values(base, ctx, field, &[id.to_string()]).await?.into_iter().next())
}

/// Works citing any of `ids` (short OpenAlex ids), most cited first, at most `n`.
pub async fn citing_works(ctx: &FetchCtx, ids: &[String], n: usize) -> Result<Vec<WorkRecord>> {
    let ids: Vec<&str> = ids.iter().filter_map(|v| filter_value(v)).take(IDS_PER_REQUEST).collect();
    if ids.is_empty() {
        return Ok(vec![]);
    }
    let query = vec![("filter", format!("cites:{}", ids.join("|"))), ("sort", "cited_by_count:desc".to_string())];
    list(API, ctx, list_query(ctx, query, n)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = r#"{"meta":{"count":2},"results":[
      {"id":"https://openalex.org/W123","doi":"https://doi.org/10.1109/MICRO.2024.ABC",
       "title":"Vector <i>units</i>  revisited","publication_date":"2024-05-02",
       "authorships":[{"author":{"display_name":"Grace Hopper"}},{"author":{"display_name":"Ada"}}],
       "abstract_inverted_index":{"We":[0],"study":[1],"vectors.":[3],"wide":[2]},
       "primary_location":{"landing_page_url":"https://ieeexplore.ieee.org/x","source":{"display_name":"MICRO"}},
       "best_oa_location":{"pdf_url":"https://example.org/p.pdf","landing_page_url":"https://example.org/p"}},
      {"id":"https://openalex.org/W456","doi":null,"title":null,"display_name":"No DOI work",
       "publication_date":"2024-05-01","authorships":[],"abstract_inverted_index":null,
       "primary_location":null,"best_oa_location":null,"open_access":{"oa_url":null}},
      {"id":"https://openalex.org/W789","doi":"https://doi.org/10.48550/arxiv.2405.00001","title":"Preprint"}
    ]}"#;

    #[test]
    fn parses_works() {
        let items = parse(FIXTURE.as_bytes()).unwrap();
        assert_eq!(items.len(), 3);
        let a = &items[0];
        assert_eq!(a.external_id, "doi:10.1109/micro.2024.abc");
        assert_eq!(a.title, "Vector units revisited");
        assert_eq!(a.abstract_text, "We study wide vectors.");
        assert_eq!(a.authors, "Grace Hopper, Ada");
        assert_eq!(a.venue, "MICRO");
        assert_eq!(a.url, "https://doi.org/10.1109/micro.2024.abc");
        assert_eq!(a.pdf_url.as_deref(), Some("https://example.org/p.pdf"));
        assert_eq!(a.published.as_deref(), Some("2024-05-02"));
        let b = &items[1];
        assert_eq!(b.external_id, "openalex:W456");
        assert_eq!(b.title, "No DOI work");
        assert_eq!(b.url, "https://openalex.org/W456");
        assert_eq!(b.pdf_url, None);
        assert_eq!(items[2].external_id, "arxiv:2405.00001");
    }

    const RECORD: &str = r#"{"results":[
      {"id":"https://openalex.org/W2626778328","doi":"https://doi.org/10.48550/arxiv.1706.03762",
       "display_name":"Attention Is All You Need","publication_year":2017,"publication_date":"2017-06-12",
       "cited_by_count":136771,
       "referenced_works":["https://openalex.org/W1","https://openalex.org/W2"],
       "keywords":[{"display_name":"transformer models"},{"display_name":"Machine translation"}],
       "topics":[{"display_name":"machine translation"},{"display_name":"Natural Language Processing Techniques"}]},
      {"id":"https://openalex.org/W9","title":"Bare","publication_date":"2020-02-01","cited_by_count":null},
      {"id":"https://openalex.org/W10","title":"","keywords":"not a list"}
    ]}"#;

    #[test]
    fn parses_work_records() {
        let list = parse_works(RECORD.as_bytes()).unwrap();
        assert_eq!(list.len(), 2);
        let a = &list[0];
        assert_eq!(a.item.external_id, "arxiv:1706.03762");
        assert_eq!(a.item.title, "Attention Is All You Need");
        assert_eq!(a.openalex_id, "W2626778328");
        assert_eq!(a.year, Some(2017));
        assert_eq!(a.cited_by_count, 136771);
        assert_eq!(a.referenced_works, ["W1", "W2"]);
        assert_eq!(a.keywords, ["transformer models", "Machine translation", "Natural Language Processing Techniques"]);
        let b = &list[1];
        assert_eq!((b.item.external_id.as_str(), b.year, b.cited_by_count), ("openalex:W9", Some(2020), 0));
        assert!(b.referenced_works.is_empty() && b.keywords.is_empty());
    }

    fn ctx(key: Option<&str>) -> FetchCtx {
        FetchCtx {
            http: reqwest::Client::new(),
            since: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("valid date"),
            max_results: 25,
            keywords: vec![],
            contact_email: None,
            api_keys: key.map(|k| [("openalex".to_string(), k.to_string())].into()).unwrap_or_default(),
            log: std::sync::Arc::new(|_| {}),
        }
    }

    #[test]
    fn builds_lookup_queries() {
        let q = list_query(&ctx(Some("k")), vec![("search", "x".into())], 500);
        assert_eq!(q[0], ("search", "x".to_string()));
        assert_eq!(q[1], ("select", SELECT.to_string()));
        assert_eq!(q[2], ("per-page", "100".to_string()));
        assert_eq!(q[3], ("api_key", "k".to_string()));
        assert!(!SELECT.contains(' '));
        assert_eq!(list_query(&ctx(None), vec![], 0).len(), 2);
        assert_eq!(filter_value(" 10.1/x "), Some("10.1/x"));
        assert_eq!(filter_value("10.1/a|b"), None);
        assert_eq!(filter_value("10.1/a,b"), None);
        assert_eq!(filter_value(" "), None);
    }

    /// Serves one canned body per connection and records each request line.
    async fn serve(bodies: Vec<&'static str>) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let base = format!("http://{}/works", listener.local_addr().expect("addr"));
        let seen = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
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

    #[tokio::test]
    async fn looks_up_and_searches_works() {
        let (base, seen) = serve(vec![RECORD, r#"{"results":[]}"#, RECORD]).await;
        let c = ctx(None);
        let w = get_work_at(&base, &c, "10.48550/arxiv.1706.03762").await.unwrap().unwrap();
        assert_eq!(w.openalex_id, "W2626778328");
        assert!(get_work_at(&base, &c, "W404").await.unwrap().is_none());
        assert_eq!(search_works_at(&base, &c, "  attention   is all ", 10, 1).await.unwrap().len(), 2);
        assert!(search_works_at(&base, &c, " ", 10, 1).await.is_err());
        let seen = seen.lock().unwrap();
        assert!(seen[0].contains("filter=doi%3A10.48550%2Farxiv.1706.03762&select="), "{}", seen[0]);
        assert!(seen[0].contains("per-page=1 "), "{}", seen[0]);
        assert!(seen[1].contains("filter=openalex%3AW404&"), "{}", seen[1]);
        assert!(seen[2].contains("search=attention+is+all&select="), "{}", seen[2]);
        assert!(seen[2].contains("per-page=10 "), "{}", seen[2]);
    }
}
