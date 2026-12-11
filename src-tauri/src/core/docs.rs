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
    let Some(url) = item.pdf_url.as_deref().filter(|u| !u.trim().is_empty()) else {
        return Ok(None);
    };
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
    core.db.call(move |c| items::set_doc_path(c, id, stored.as_deref())).await?;
    Ok(path)
}
