//! Item sources.
//!
//! Public API used by the rest of the app:
//!   registry() -> Vec<SourceInfo>
//!   fetch(kind, ctx, params) -> Result<Vec<NewItem>>
//!   download_document(http, url, dest_dir, file_stem, log) -> Result<Option<PathBuf>>
//!
//! Each source lives in its own module with `info()`, an async `fetch()` that does the
//! network work and a pure `parse()` that is unit-tested against fixture payloads.

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::Value;

use crate::events::LogFn;
use crate::models::{NewItem, SourceInfo};

mod arxiv;
mod crossref;
mod download;
mod feed;
mod github;
mod google_news;
mod hackernews;
mod openalex;
mod pubmed;
mod reddit;
mod rss;
mod semantic_scholar;
mod util;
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
    pub log: LogFn,
}

/// Every available source kind with its settings form, in display order.
pub fn registry() -> Vec<SourceInfo> {
    vec![
        arxiv::info(),
        openalex::info(),
        semantic_scholar::info(),
        pubmed::info(),
        crossref::info(),
        rss::info(),
        google_news::info(),
        hackernews::info(),
        reddit::info(),
        github::info(),
        youtube::info(),
    ]
}

/// Fetches recent items from one source. The result is deduplicated, limited to
/// `ctx.since` and `ctx.max_results`, and sorted newest first.
pub async fn fetch(kind: &str, ctx: &FetchCtx, params: &Value) -> Result<Vec<NewItem>> {
    let items = match kind {
        "arxiv" => arxiv::fetch(ctx, params).await?,
        "openalex" => openalex::fetch(ctx, params).await?,
        "semantic_scholar" => semantic_scholar::fetch(ctx, params).await?,
        "pubmed" => pubmed::fetch(ctx, params).await?,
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
    use std::sync::Arc;

    use super::*;

    fn ctx() -> FetchCtx {
        FetchCtx {
            http: reqwest::Client::new(),
            since: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).expect("valid date"),
            max_results: 10,
            keywords: vec![],
            contact_email: None,
            log: Arc::new(|_| {}),
        }
    }

    #[test]
    fn registry_is_well_formed() {
        let reg = registry();
        assert_eq!(reg.len(), 11);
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
            "google_news",
            "semantic_scholar",
        ] {
            assert!(fetch(kind, &c, &serde_json::json!({})).await.is_err(), "{kind} should fail without params");
        }
        assert!(fetch("github", &c, &serde_json::json!({"searchRepos": false})).await.is_err());
    }
}
