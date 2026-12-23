//! Document (PDF) downloads for items.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use super::app::Core;
use super::db::items;
use super::paths::sanitize;
use crate::models::{Item, Topic};
use crate::sources::{self, WorkRef};

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(30);

/// The DOI of an item's paper, from its id or its links. arXiv's own DOIs are left out: its
/// PDFs follow from the paper's page.
fn doi_of(item: &Item) -> Option<String> {
    let pages = item.also_on.iter().map(|c| c.url.as_str());
    let urls: Vec<&str> =
        [Some(item.url.as_str()), item.pdf_url.as_deref()].into_iter().flatten().chain(pages).collect();
    match sources::item_work_ref(&item.external_id, &urls, "")? {
        WorkRef::Doi(doi) if !doi.starts_with("10.48550/") => Some(doi),
        _ => None,
    }
}

/// Free copies of the item's paper Unpaywall knows, when the reader allows the lookup and has
/// given the contact email the service asks for. Empty on any failure: this is a fallback.
async fn open_access_links(core: &Arc<Core>, topic: &Topic, item: &Item) -> Vec<String> {
    let settings = core.settings();
    let email = settings.contact_email.trim();
    let Some(doi) = doi_of(item).filter(|_| settings.open_access_lookup && !email.is_empty()) else {
        return vec![];
    };
    let lookup = sources::open_access_pdfs(&core.http, &doi, email);
    match tokio::time::timeout(LOOKUP_TIMEOUT, lookup).await {
        Ok(Ok(links)) => links,
        Ok(Err(e)) => {
            core.info(Some(topic.id), format!("Unpaywall lookup failed for {doi}: {e:#}"));
            vec![]
        }
        Err(_) => vec![],
    }
}

/// Local document path of the item, downloading it first when needed.
/// Ok(None) when the item has no downloadable document.
pub async fn ensure(core: &Arc<Core>, topic: &Topic, item: &Item) -> Result<Option<PathBuf>> {
    if let Some(p) = item.doc_path.as_deref().map(Path::new) {
        if p.is_file() {
            return Ok(Some(p.to_path_buf()));
        }
    }
    // An item stored without a PDF link (an older scan, a feed that gives none) may still have
    // one that follows from its page, or from the page of another source that reported it.
    let stored = item.pdf_url.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(str::to_string);
    let guessed = || {
        let pages = std::iter::once(item.url.as_str()).chain(item.also_on.iter().map(|c| c.url.as_str()));
        pages.filter_map(sources::pdf_url_for).next()
    };
    let known = stored.is_some();
    let first = stored.or_else(guessed);

    let dir = core.topic_docs_dir(topic);
    let stem = sanitize(&item.external_id, 80);
    let log = core.log_fn(Some(topic.id));
    let download = |url: String| {
        let (dir, stem, log) = (&dir, &stem, &log);
        async move {
            tokio::fs::create_dir_all(dir)
                .await
                .with_context(|| format!("cannot create the folder {}", dir.display()))?;
            let fut = sources::download_document(&core.http, &url, dir, stem, log);
            let path = tokio::time::timeout(DOWNLOAD_TIMEOUT, fut)
                .await
                .map_err(|_| anyhow!("download timed out after {} s", DOWNLOAD_TIMEOUT.as_secs()))??;
            Ok::<_, anyhow::Error>(path.map(|p| (p, url)))
        }
    };

    // The item's own link first; when it gives no PDF (no link, a paywall, a site that only
    // serves browsers), a free copy of the paper elsewhere.
    let mut found = match first.clone() {
        Some(url) => download(url).await,
        None => Ok(None),
    };
    if !matches!(found, Ok(Some(_))) {
        for url in open_access_links(core, topic, item).await {
            if Some(&url) == first.as_ref() {
                continue;
            }
            if let Ok(Some(hit)) = download(url).await {
                core.info(Some(topic.id), format!("Open-access copy found for \"{}\": {}", item.title, hit.1));
                found = Ok(Some(hit));
                break;
            }
        }
    }
    let Some((path, url)) = found? else {
        return Ok(None);
    };

    let id = item.id;
    let stored = path.to_string_lossy().to_string();
    // The link that worked is kept when the item had none.
    let link = (!known).then_some(url);
    core.db
        .call(move |c| {
            if let Some(link) = link {
                items::fill_pdf_url(c, id, &link)?;
            }
            items::set_doc_path(c, id, Some(&stored))
        })
        .await?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ItemCopy;

    #[test]
    fn finds_the_doi_of_an_item() {
        let item = |id: &str, url: &str| Item { external_id: id.into(), url: url.into(), ..Default::default() };
        assert_eq!(doi_of(&item("doi:10.1000/Xyz", "")).as_deref(), Some("10.1000/xyz"));
        assert_eq!(doi_of(&item("rss:1", "https://doi.org/10.5555/abc")).as_deref(), Some("10.5555/abc"));
        assert_eq!(doi_of(&item("arxiv:2401.01234", "https://arxiv.org/abs/2401.01234")), None);
        assert_eq!(doi_of(&item("hn:1", "https://example.org/post")), None, "a title is no DOI");
        let mut copy = item("hn:2", "https://example.org/post");
        copy.also_on = vec![ItemCopy { url: "https://doi.org/10.7/z".into(), ..Default::default() }];
        assert_eq!(doi_of(&copy).as_deref(), Some("10.7/z"));
    }
}
