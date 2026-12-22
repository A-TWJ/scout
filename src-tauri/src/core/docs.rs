//! Document (PDF) downloads for items.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};

use super::app::Core;
use super::db::items;
use super::paths::sanitize;
use crate::models::{Item, Topic};
use crate::sources;

const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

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
    let Some(url) = stored.or_else(guessed) else {
        return Ok(None);
    };
    let url = url.as_str();
    let dir = core.topic_docs_dir(topic);
    tokio::fs::create_dir_all(&dir).await.with_context(|| format!("cannot create the folder {}", dir.display()))?;
    let stem = sanitize(&item.external_id, 80);
    let log = core.log_fn(Some(topic.id));
    let fut = sources::download_document(&core.http, url, &dir, &stem, &log);
    let path = tokio::time::timeout(DOWNLOAD_TIMEOUT, fut)
        .await
        .map_err(|_| anyhow!("download timed out after {} s", DOWNLOAD_TIMEOUT.as_secs()))??;
    let id = item.id;
    let stored = path.as_ref().map(|p| p.to_string_lossy().to_string());
    let link = (!known && path.is_some()).then(|| url.to_string());
    core.db
        .call(move |c| {
            if let Some(link) = link {
                items::fill_pdf_url(c, id, &link)?;
            }
            items::set_doc_path(c, id, stored.as_deref())
        })
        .await?;
    Ok(path)
}
