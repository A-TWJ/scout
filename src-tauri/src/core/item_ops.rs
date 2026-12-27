//! Item-level operations used by commands: export, open document, source preview, usage.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use serde_json::Value;

use super::app::{now, Core};
use super::db::{annotations, items, topics, usage};
use super::jobs::{self, JobKind};
use super::{docs, export};
use crate::models::{ItemId, MoveResult, NewItem, ReaderDoc, TopicId, UsageSummary};
use crate::sources::{self, FetchCtx};

const PREVIEW_DAYS: i64 = 30;
const PREVIEW_MAX: u32 = 10;
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(60);

async fn topic_names(core: &Arc<Core>) -> Result<HashMap<TopicId, String>> {
    let list = core.db.call(|c| topics::list_all(c)).await?;
    Ok(list.into_iter().map(|t| (t.id, t.name)).collect())
}

/// Moves items to another topic, or to My papers, with everything they have: document,
/// analysis, questions, stars. Their triage was for where they were, so they are triaged
/// again when the new place scores what comes in. Items it already has stay where they are.
pub async fn move_items(core: &Arc<Core>, ids: Vec<ItemId>, dest: TopicId) -> Result<MoveResult> {
    let topic = core.db.call(move |c| topics::require(c, dest)).await?;
    let (moved, already_there) = core.db.call(move |c| items::move_to(c, &ids, dest)).await?;
    if !moved.is_empty() {
        core.info(Some(dest), format!("Moved {} item(s) to {}.", moved.len(), topic.name));
        let ids = moved.clone();
        let list = core.db.call(move |c| items::get_many(c, &ids)).await?;
        let dir = core.topic_docs_dir(&topic);
        for item in &list {
            if let Err(e) = move_document(core, item, &dir).await {
                core.warn(Some(dest), format!("Couldn't move the document of “{}”: {e:#}", item.title));
            }
        }
        // An analysis outranks a triage: triaging an analyzed item again would change nothing.
        let unanalyzed: Vec<ItemId> = list.iter().filter(|it| it.analysis.is_none()).map(|it| it.id).collect();
        if topic.automation.auto_triage && !unanalyzed.is_empty() {
            let _ = jobs::enqueue(core, JobKind::Triage, unanalyzed).await;
        }
        core.sink.items_changed(None);
    }
    Ok(MoveResult { moved: moved.len() as u32, already_there })
}

/// Puts a moved item's document in its new place's folder: the folder it leaves may download a
/// file of the same name again, and the two must not be one file.
async fn move_document(core: &Arc<Core>, item: &crate::models::Item, dir: &std::path::Path) -> Result<()> {
    let Some(old) = item.doc_path.as_deref().map(PathBuf::from).filter(|p| p.is_file()) else {
        return Ok(());
    };
    if old.parent() == Some(dir) {
        return Ok(());
    }
    let Some(name) = old.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return Ok(());
    };
    tokio::fs::create_dir_all(dir).await.with_context(|| format!("cannot create the folder {}", dir.display()))?;
    let mut new = dir.join(&name);
    if new.exists() {
        new = dir.join(format!("{}-{name}", item.id));
    }
    if tokio::fs::rename(&old, &new).await.is_err() {
        // Another drive: copy, then drop the original.
        tokio::fs::copy(&old, &new).await.with_context(|| format!("cannot write {}", new.display()))?;
        let _ = tokio::fs::remove_file(&old).await;
    }
    let (id, stored) = (item.id, new.to_string_lossy().to_string());
    core.db.call(move |c| items::set_doc_path(c, id, Some(&stored))).await
}

/// Writes the export and returns the final path (the extension is added when missing).
pub async fn export_items(core: &Arc<Core>, ids: Vec<ItemId>, format: &str, path: &str) -> Result<String> {
    if ids.is_empty() {
        return Err(anyhow!("Select at least one item to export."));
    }
    if path.trim().is_empty() {
        return Err(anyhow!("Choose where to save the export."));
    }
    let (list, notes) =
        core.db.call(move |c| Ok((items::get_many(c, &ids)?, annotations::for_items(c, &ids)?))).await?;
    let names = topic_names(core).await?;
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let text = export::render(format, &list, &names, &notes, &today)?;
    let mut path = PathBuf::from(path.trim());
    if path.extension().is_none() {
        path.set_extension(export::extension(format));
    }
    tokio::fs::write(&path, text).await.with_context(|| format!("cannot write {}", path.display()))?;
    core.info(None, format!("Exported {} item(s) to {}", list.len(), path.display()));
    Ok(path.to_string_lossy().to_string())
}

pub enum DocTarget {
    File(PathBuf),
    /// No document: the item's page. `needs_browser`: its site gave the PDF only to a browser.
    Url {
        url: String,
        needs_browser: bool,
    },
}

/// The local document (downloaded if needed), else the item's web page.
pub async fn document(core: &Arc<Core>, id: ItemId) -> Result<DocTarget> {
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let tid = item.topic_id;
    let topic = core.db.call(move |c| topics::require(c, tid)).await?;
    let mut needs_browser = false;
    match docs::ensure(core, &topic, &item).await {
        Ok(Some(p)) => {
            core.sink.items_changed(Some(tid));
            return Ok(DocTarget::File(p));
        }
        Ok(None) => {}
        Err(e) => {
            needs_browser = e.downcast_ref::<crate::sources::NeedsBrowser>().is_some();
            core.warn(Some(tid), format!("The document was not downloaded: {e:#}"));
        }
    }
    let url = [item.pdf_url.as_deref(), Some(item.url.as_str())]
        .into_iter()
        .flatten()
        .find(|u| u.starts_with("http://") || u.starts_with("https://"))
        .ok_or_else(|| anyhow!("This item has no document or link to open."))?;
    Ok(DocTarget::Url { url: url.to_string(), needs_browser })
}

/// Largest document the in-app reader takes; a bigger one opens in the system's viewer.
const MAX_READER_BYTES: u64 = 150 * 1024 * 1024;

/// The item's document as a file, downloaded first when needed, with whether it is a PDF.
async fn local_document(core: &Arc<Core>, id: ItemId) -> Result<std::result::Result<(PathBuf, bool, u64), bool>> {
    let path = match document(core, id).await? {
        DocTarget::File(path) => path,
        DocTarget::Url { needs_browser, .. } => return Ok(Err(needs_browser)),
    };
    let mut head = [0u8; 1024];
    let (n, len) = {
        use tokio::io::AsyncReadExt;
        let mut f = tokio::fs::File::open(&path).await.with_context(|| format!("cannot open {}", path.display()))?;
        (f.read(&mut head).await?, f.metadata().await?.len())
    };
    Ok(Ok((path, crate::ai::is_pdf(&head[..n]), len)))
}

/// What opening the item's document comes to: Scout's own reader for a PDF, the system's
/// viewer for anything else, the web page when there is no document.
pub async fn reader_document(core: &Arc<Core>, id: ItemId) -> Result<ReaderDoc> {
    Ok(match local_document(core, id).await? {
        Ok((_, true, bytes)) if bytes <= MAX_READER_BYTES => {
            ReaderDoc { kind: "pdf".into(), bytes, needs_browser: false }
        }
        Ok((_, _, bytes)) => ReaderDoc { kind: "file".into(), bytes, needs_browser: false },
        Err(needs_browser) => ReaderDoc { kind: "link".into(), bytes: 0, needs_browser },
    })
}

/// The bytes of the item's PDF, for the reader. Only ever a file Scout keeps as an item's document.
pub async fn document_bytes(core: &Arc<Core>, id: ItemId) -> Result<Vec<u8>> {
    match local_document(core, id).await? {
        Ok((path, true, bytes)) if bytes <= MAX_READER_BYTES => {
            tokio::fs::read(&path).await.with_context(|| format!("cannot read {}", path.display()))
        }
        _ => Err(anyhow!("This item has no PDF to show here.")),
    }
}

pub async fn preview(core: &Arc<Core>, kind: &str, params: Value, keywords: Vec<String>) -> Result<Vec<NewItem>> {
    let settings = core.settings();
    let ctx = FetchCtx {
        http: core.http.clone(),
        since: chrono::Local::now().date_naive() - chrono::Duration::days(PREVIEW_DAYS),
        max_results: PREVIEW_MAX,
        keywords: keywords.into_iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect(),
        contact_email: Some(settings.contact_email).filter(|e| !e.is_empty()),
        api_keys: super::source_keys::load(core).await,
        log: core.log_fn(None),
    };
    let params = if params.is_null() { serde_json::json!({}) } else { params };
    let mut list = tokio::time::timeout(PREVIEW_TIMEOUT, sources::fetch(kind, &ctx, &params))
        .await
        .map_err(|_| anyhow!("The source did not answer within {} s.", PREVIEW_TIMEOUT.as_secs()))??;
    list.truncate(PREVIEW_MAX as usize);
    Ok(list)
}

pub async fn usage_summary(core: &Arc<Core>, days: u32) -> Result<UsageSummary> {
    let names = topic_names(core).await?;
    core.db.call(move |c| usage::summary(c, days, now(), &names)).await
}
