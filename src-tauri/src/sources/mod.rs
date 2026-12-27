//! Item sources.
//!
//! Public API used by the rest of the app:
//!   registry() -> Vec<SourceInfo>
//!   fetch(kind, ctx, params) -> Result<Vec<NewItem>>
//!   download_document(http, url, dest_dir, file_stem, log) -> Result<Option<PathBuf>>
//!   resolve_paper(ctx, work) / search_authors(ctx, query) -> what can be followed on OpenAlex
//!   search_works / lookup_work / get_works / works_by_dois / citing_works -> OpenAlex work records
//!
//! Each source lives in its own module with `info()`, an async `fetch()` that does the
//! network work and a pure `parse()` that is unit-tested against fixture payloads.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use once_cell::sync::Lazy;
use serde_json::Value;

use crate::events::LogFn;
use crate::models::{FollowAuthor, FollowTargets, NewItem, SourceInfo};

mod arxiv;
mod crossref;
mod download;
mod europepmc;
mod feed;
mod follow;
mod github;
mod google_news;
mod hackernews;
mod openalex;
mod pubmed;
mod reddit;
mod rss;
mod semantic_scholar;
mod unpaywall;
pub(crate) mod util;
mod youtube;

pub struct FetchCtx {
    pub http: reqwest::Client,
    /// Only items published on or after this date.
    pub since: chrono::NaiveDate,
    pub max_results: u32,
    /// The topic's keywords. Sources with `uses_keywords` search with these
    /// unless their own params override them.
    pub keywords: Vec<String>,
    pub contact_email: Option<String>,
    /// API keys the user stored, by source kind.
    pub api_keys: HashMap<String, String>,
    pub log: LogFn,
}

/// Every available source kind with its settings form, in display order.
pub fn registry() -> Vec<SourceInfo> {
    vec![
        arxiv::info(),
        openalex::info(),
        follow::citations_info(),
        follow::author_info(),
        semantic_scholar::info(),
        pubmed::info(),
        europepmc::info(),
        crossref::info(),
        rss::info(),
        google_news::info(),
        hackernews::info(),
        reddit::info(),
        github::info(),
        youtube::info(),
    ]
}

pub use download::{document_path, looks_like_pdf, NeedsBrowser, MAX_DOC_BYTES};
pub use follow::{
    arxiv_doi, doi_in_link, followed_key, item_work_ref, parse_work_ref, source_config as follow_source, WorkRef,
};
pub use openalex::{WorkRecord, IDS_PER_REQUEST};
pub use unpaywall::pdf_links as open_access_pdfs;
pub use util::{known_id_from_url, pdf_url_for};

/// Source kinds that follow one paper or author rather than searching.
pub const FOLLOW_KINDS: [&str; 2] = [follow::CITATIONS, follow::AUTHOR];

/// Source kinds that report papers (category "research").
pub fn research_kinds() -> Vec<String> {
    registry().into_iter().filter(|s| s.category == "research").map(|s| s.kind).collect()
}

/// Source kinds that accept an optional API key.
pub fn kinds_with_api_key() -> Vec<String> {
    registry().into_iter().filter(|s| s.api_key.is_some()).map(|s| s.kind).collect()
}

/// The service a source kind queries. Kinds that query the same service share its lock.
fn service(kind: &str) -> &str {
    match kind {
        follow::CITATIONS | follow::AUTHOR => "openalex",
        k => k,
    }
}

/// One lock per service: two sources of the same kind (in one topic, or a preview during
/// a scan) never query a service at the same time.
fn kind_lock(kind: &str) -> Arc<tokio::sync::Mutex<()>> {
    static LOCKS: Lazy<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = Lazy::new(Default::default);
    let mut locks = LOCKS.lock().unwrap_or_else(|e| e.into_inner());
    locks.entry(service(kind).to_string()).or_default().clone()
}

/// Fetches recent items from one source. The result is deduplicated, limited to
/// `ctx.since` and `ctx.max_results`, and sorted newest first.
pub async fn fetch(kind: &str, ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let _one_at_a_time = kind_lock(kind).lock_owned().await;
    let items = match kind {
        "arxiv" => arxiv::fetch(ctx, params).await?,
        "openalex" => openalex::fetch(ctx, params).await?,
        follow::CITATIONS => follow::fetch_citations(ctx, params).await?,
        follow::AUTHOR => follow::fetch_author(ctx, params).await?,
        "semantic_scholar" => semantic_scholar::fetch(ctx, params).await?,
        "pubmed" => pubmed::fetch(ctx, params).await?,
        "europepmc" => europepmc::fetch(ctx, params).await?,
        "crossref" => crossref::fetch(ctx, params).await?,
        "rss" => rss::fetch(ctx, params).await?,
        "google_news" => google_news::fetch(ctx, params).await?,
        "hackernews" => hackernews::fetch(ctx, params).await?,
        "reddit" => reddit::fetch(ctx, params).await?,
        "github" => github::fetch(ctx, params).await?,
        "youtube" => youtube::fetch(ctx, params).await?,
        _ => anyhow::bail!("Unknown source type \"{kind}\""),
    };
    Ok(util::finalize(kind, items, ctx.since, ctx.max_results))
}

/// Finds a paper on OpenAlex with its first authors, to follow its citations or authors.
/// Waits for other OpenAlex requests like a source of that kind.
pub async fn resolve_paper(ctx: &FetchCtx, work: &WorkRef) -> Result<FollowTargets> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    follow::resolve_paper(ctx, work).await
}

/// OpenAlex authors matching a name, ORCID or author id, to follow their new work.
pub async fn search_authors(ctx: &FetchCtx, query: &str) -> Result<Vec<FollowAuthor>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    follow::search_authors(ctx, query).await
}

// OpenAlex work lookups. Each waits for other OpenAlex requests, so it never runs beside a
// scan's OpenAlex sources.

/// Works matching words of a title or abstract, most relevant first, at most `n`.
pub async fn search_works(ctx: &FetchCtx, query: &str, n: usize, page: u32) -> Result<Vec<WorkRecord>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    openalex::search_works(ctx, query, n, page).await
}

/// The work an id names (OpenAlex id or DOI; arXiv ids as their DOI). A title is searched
/// and only an exact title match counts. None when OpenAlex does not know it.
pub async fn lookup_work(ctx: &FetchCtx, work: &WorkRef) -> Result<Option<WorkRecord>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    match work {
        WorkRef::OpenAlex(id) | WorkRef::Doi(id) | WorkRef::Pmid(id) => openalex::get_work(ctx, id).await,
        WorkRef::Title(title) => {
            let want = follow::title_key(title);
            let found = openalex::search_works(ctx, title, 10, 1).await?;
            Ok(found.into_iter().find(|w| !want.is_empty() && follow::title_key(&w.item.title) == want))
        }
    }
}

/// Works by short OpenAlex id ("W…"), unknown ones left out.
pub async fn get_works(ctx: &FetchCtx, ids: &[String]) -> Result<Vec<WorkRecord>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    openalex::get_works(ctx, ids).await
}

/// Works by bare DOI, unknown ones left out.
pub async fn works_by_dois(ctx: &FetchCtx, dois: &[String]) -> Result<Vec<WorkRecord>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    openalex::works_by_dois(ctx, dois).await
}

/// Works citing any of `ids` (short OpenAlex ids), most cited first, at most `n`.
pub async fn citing_works(ctx: &FetchCtx, ids: &[String], n: usize) -> Result<Vec<WorkRecord>> {
    let _one_at_a_time = kind_lock("openalex").lock_owned().await;
    openalex::citing_works(ctx, ids, n).await
}

/// Download a PDF (or other document) to `dest_dir/<file_stem>.pdf`.
/// Returns Ok(None) when the URL is not a document (e.g. a landing page) or is too large.
/// An existing file larger than 1 KB is reused.
pub async fn download_document(
    http: &reqwest::Client,
    url: &str,
    dest_dir: &Path,
    file_stem: &str,
    log: &LogFn,
) -> Result<Option<PathBuf>> {
    download::download_document(http, url, dest_dir, file_stem, log).await
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn ctx() -> FetchCtx {
        FetchCtx {
            http: reqwest::Client::new(),
            since: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("valid date"),
            max_results: 10,
            keywords: vec![],
            contact_email: None,
            api_keys: HashMap::new(),
            log: Arc::new(|_| {}),
        }
    }

    #[test]
    fn registry_is_well_formed() {
        let reg = registry();
        assert_eq!(reg.len(), 14);
        let mut kinds = HashSet::new();
        for info in &reg {
            assert!(kinds.insert(info.kind.clone()), "duplicate kind {}", info.kind);
            assert!(!info.name.is_empty() && !info.description.is_empty());
            assert!(["research", "news", "community", "code", "general"].contains(&info.category.as_str()));
            let mut keys = HashSet::new();
            for f in &info.fields {
                assert!(keys.insert(f.key.clone()), "duplicate field {} in {}", f.key, info.kind);
                assert!(
                    !f.label.is_empty() && !f.help.is_empty(),
                    "field {} of {} needs label and help",
                    f.key,
                    info.kind
                );
            }
        }
    }

    #[test]
    fn follow_kinds_share_the_openalex_lock() {
        assert!(Arc::ptr_eq(&kind_lock("citations"), &kind_lock("openalex")));
        assert!(Arc::ptr_eq(&kind_lock("author"), &kind_lock("openalex")));
        assert!(!Arc::ptr_eq(&kind_lock("arxiv"), &kind_lock("openalex")));
        for kind in FOLLOW_KINDS {
            assert!(research_kinds().iter().any(|k| k == kind));
        }
    }

    #[test]
    fn api_key_sources() {
        assert_eq!(kinds_with_api_key(), ["openalex", "semantic_scholar", "pubmed", "github"]);
        for info in registry().into_iter().filter_map(|s| s.api_key) {
            assert!(!info.help.is_empty() && info.url.starts_with("https://"));
        }
    }

    #[test]
    fn fetch_future_is_send() {
        fn assert_send<T: Send>(_: T) {}
        let c = ctx();
        let params = Value::Null;
        assert_send(fetch("rss", &c, &params));
        let log: LogFn = Arc::new(|_| {});
        assert_send(download_document(&c.http, "https://x", Path::new("."), "x", &log));
    }

    #[tokio::test]
    async fn unknown_kind_and_missing_params_fail_cleanly() {
        let c = ctx();
        let e = fetch("nope", &c, &Value::Null).await.unwrap_err().to_string();
        assert!(e.contains("Unknown source type"), "{e}");
        // No feeds / keywords configured: these fail before any network access.
        for kind in [
            "rss",
            "openalex",
            "arxiv",
            "reddit",
            "youtube",
            "hackernews",
            "crossref",
            "pubmed",
            "europepmc",
            "google_news",
            "semantic_scholar",
            "citations",
            "author",
        ] {
            assert!(fetch(kind, &c, &serde_json::json!({})).await.is_err(), "{kind} should fail without params");
        }
        assert!(fetch("github", &c, &serde_json::json!({"searchRepos": false})).await.is_err());
    }
}
