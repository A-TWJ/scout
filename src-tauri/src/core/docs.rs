//! Document (PDF) downloads for items.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use super::app::Core;
use super::db::{items, topics};
use super::paths::sanitize;
use crate::models::{Item, ItemId, Topic};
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

/// The PDF link an item has, if any.
fn stored_link(item: &Item) -> Option<String> {
    item.pdf_url.as_deref().map(str::trim).filter(|u| !u.is_empty()).map(str::to_string)
}

/// The link an item's PDF is downloaded from: its own or, for an item stored without one (an
/// older scan, a feed that gives none), the one that follows from its page, or from the page
/// of another source that reported it.
fn pdf_link(item: &Item) -> Option<String> {
    stored_link(item).or_else(|| {
        let pages = std::iter::once(item.url.as_str()).chain(item.also_on.iter().map(|c| c.url.as_str()));
        pages.filter_map(sources::pdf_url_for).next()
    })
}

/// The name an item's document is kept under, without its extension.
fn stem_of(item: &Item) -> String {
    sanitize(&item.external_id, 80)
}

/// An item's PDF for something else to fetch (a browser window, for a site that answers only
/// browsers): where it is, the item's own page, and the folder and name it is kept under.
pub struct Wanted {
    pub item: Item,
    pub url: String,
    pub folder: PathBuf,
    pub stem: String,
}

pub async fn wanted(core: &Arc<Core>, id: ItemId) -> Result<Wanted> {
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let tid = item.topic_id;
    let topic = core.db.call(move |c| topics::require(c, tid)).await?;
    let url = pdf_link(&item).ok_or_else(|| anyhow!("This item has no PDF link."))?;
    Ok(Wanted { folder: core.topic_docs_dir(&topic), stem: stem_of(&item), url, item })
}

/// Takes a file fetched for an item as its document, if it is a PDF of a size Scout keeps.
/// The file is moved into place; one that is refused is deleted.
pub async fn adopt(core: &Arc<Core>, wanted: &Wanted, file: &Path) -> Result<PathBuf> {
    let checked = async {
        use tokio::io::AsyncReadExt;
        let mut head = [0u8; 1024];
        let mut f = tokio::fs::File::open(file).await.context("nothing was fetched")?;
        let n = f.read(&mut head).await?;
        if !sources::looks_like_pdf(&head[..n]) {
            return Err(anyhow!("What came from {} is not a PDF.", wanted.url));
        }
        if f.metadata().await?.len() as usize > sources::MAX_DOC_BYTES {
            return Err(anyhow!("The document is larger than {} MB.", sources::MAX_DOC_BYTES / (1024 * 1024)));
        }
        Ok(())
    };
    if let Err(e) = checked.await {
        let _ = tokio::fs::remove_file(file).await;
        return Err(e);
    }
    let path = sources::document_path(&wanted.folder, &wanted.stem);
    if tokio::fs::rename(file, &path).await.is_err() {
        tokio::fs::copy(file, &path).await.with_context(|| format!("cannot write {}", path.display()))?;
        let _ = tokio::fs::remove_file(file).await;
    }
    let (id, tid) = (wanted.item.id, wanted.item.topic_id);
    let stored = path.to_string_lossy().to_string();
    let link = stored_link(&wanted.item).is_none().then(|| wanted.url.clone());
    core.db
        .call(move |c| {
            if let Some(link) = link {
                items::fill_pdf_url(c, id, &link)?;
            }
            items::set_doc_path(c, id, Some(&stored))
        })
        .await?;
    core.sink.items_changed(Some(tid));
    Ok(path)
}

/// Local document path of the item, downloading it first when needed.
/// Ok(None) when the item has no downloadable document.
pub async fn ensure(core: &Arc<Core>, topic: &Topic, item: &Item) -> Result<Option<PathBuf>> {
    if let Some(p) = item.doc_path.as_deref().map(Path::new) {
        if p.is_file() {
            return Ok(Some(p.to_path_buf()));
        }
    }
    let known = stored_link(item).is_some();
    let first = pdf_link(item);

    let dir = core.topic_docs_dir(topic);
    let stem = stem_of(item);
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
