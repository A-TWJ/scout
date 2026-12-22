//! One scan of one topic: collect → dedupe/insert → triage → download → analyze → notify.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use futures::stream::{self, StreamExt};

use super::app::{now, Core};
use super::db::{items, topics};
use super::jobs::{analyze_one, feedback_examples, triage_one, ChangeThrottle};
use super::{dispatch, docs, providers};

use crate::models::{DownloadPolicy, Item, ItemId, NewItem, Topic, TopicId};
use crate::sources::{self, FetchCtx};

const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
const DOWNLOAD_CONCURRENCY: usize = 3;
/// A scan tries an item's failed triage again while it has failed fewer times than this in a row.
const AUTO_RETRIES: u32 = 3;
/// The same for a failed deep analysis, which costs far more: one more go.
const AUTO_ANALYSIS_RETRIES: u32 = 2;
/// Unfinished items of earlier scans one scan takes on.
const AUTO_RETRY_ITEMS: u32 = 50;

#[derive(Debug, Default, Clone)]
pub struct ScanReport {
    pub fetched: usize,
    pub new_items: usize,
    /// New copies linked to an existing or new item instead of being shown on their own.
    pub linked: usize,
    pub triaged: usize,
    pub downloaded: usize,
    pub analyzed: usize,
    pub failed_sources: usize,
    pub cancelled: bool,
}

/// Drops items whose title or abstract contains an excluded keyword (case-insensitive).
pub fn drop_excluded(items: Vec<NewItem>, excluded: &[String]) -> Vec<NewItem> {
    let words: Vec<String> = excluded.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return items;
    }
    items
        .into_iter()
        .filter(|it| {
            let hay = format!("{}\n{}", it.title, it.abstract_text).to_lowercase();
            !words.iter().any(|w| hay.contains(w.as_str()))
        })
        .collect()
}

pub async fn scan_topic(core: &Arc<Core>, topic_id: TopicId) -> Result<ScanReport> {
    let topic = core.db.call(move |c| topics::require(c, topic_id)).await?;
    let started = Instant::now();
    core.info(Some(topic_id), format!("Scan started: {}", topic.name));
    let res = run(core, &topic).await;
    // Even a failed or stopped scan counts, so a broken source does not cause a retry loop.
    let _ = core.db.call(move |c| topics::set_last_scan(c, topic_id, now())).await;
    core.status.scan_finished();
    core.sink.items_changed(Some(topic_id));
    match &res {
        Ok(r) => {
            let secs = started.elapsed().as_secs();
            let mut msg = format!(
                "Scan {} in {secs} s: {} fetched, {} new, {} triaged, {} downloaded, {} analyzed",
                if r.cancelled { "stopped" } else { "finished" },
                r.fetched,
                r.new_items,
                r.triaged,
                r.downloaded,
                r.analyzed
            );
            if r.linked > 0 {
                msg.push_str(&format!(", {} linked to items from other sources", r.linked));
            }
            if r.failed_sources > 0 {
                msg.push_str(&format!(", {} source(s) failed", r.failed_sources));
            }
            core.info(Some(topic_id), format!("{msg}."));
        }
        Err(e) => core.error(Some(topic_id), format!("Scan failed: {e:#}")),
    }
    res
}

fn cancelled(core: &Core, report: &mut ScanReport) -> bool {
    if core.scheduler.is_cancelled() {
        report.cancelled = true;
    }
    report.cancelled
}

async fn run(core: &Arc<Core>, topic: &Topic) -> Result<ScanReport> {
    let mut report = ScanReport::default();
    let tid = topic.id;
    let settings = core.settings();

    // ---- collect
    let enabled: Vec<_> = topic.sources.iter().filter(|s| s.enabled).cloned().collect();
    if enabled.is_empty() {
        core.warn(Some(tid), "This topic has no enabled sources.");
        return Ok(report);
    }
    core.status.scan_phase(tid, &topic.name, "collecting", enabled.len() as u32);
    let since = chrono::Local::now().date_naive() - chrono::Duration::days(topic.lookback_days.max(1) as i64);
    let ctx = FetchCtx {
        http: core.http.clone(),
        since,
        max_results: topic.max_results_per_source.max(1),
        keywords: topic.keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect(),
        contact_email: Some(settings.contact_email.clone()).filter(|e| !e.is_empty()),
        api_keys: super::source_keys::load(core).await,
        log: core.log_fn(Some(tid)),
    };
    let fetches = enabled.iter().map(|src| {
        let ctx = &ctx;
        async move {
            let r = match tokio::time::timeout(FETCH_TIMEOUT, sources::fetch(&src.kind, ctx, &src.params)).await {
                Ok(r) => r,
                Err(_) => Err(anyhow::anyhow!("timed out after {} s", FETCH_TIMEOUT.as_secs())),
            };
            core.status.scan_tick();
            (src, r)
        }
    });
    let mut collected: Vec<NewItem> = vec![];
    for (src, r) in futures::future::join_all(fetches).await {
        let label = if src.label.is_empty() { &src.kind } else { &src.label };
        match r {
            Ok(list) => {
                core.info(Some(tid), format!("{label}: {} item(s)", list.len()));
                collected.extend(list);
            }
            Err(e) => {
                report.failed_sources += 1;
                core.error(Some(tid), format!("{label}: {e:#}"));
            }
        }
    }
    report.fetched = collected.len();
    if cancelled(core, &mut report) {
        return Ok(report);
    }

    let kept = drop_excluded(collected, &topic.excluded_keywords);
    if kept.len() < report.fetched {
        core.info(Some(tid), format!("{} item(s) dropped by excluded keywords.", report.fetched - kept.len()));
    }
    // Copies of the same work from other sources are linked to their primary here; only the
    // new primaries go on to triage, analysis and notification.
    let inserted = core.db.call(move |c| items::insert_new(c, tid, &kept, now())).await?;
    let new_ids: Vec<ItemId> = inserted.new;
    report.new_items = new_ids.len();
    report.linked = inserted.linked;
    core.sink.items_changed(Some(tid));

    // Items earlier scans left unscored, or whose scoring failed for a passing reason, get
    // another go with this scan, a few times at most.
    let auto = &topic.automation;
    // Only what this topic does on its own, and only items of its look-back window: an old
    // backlog is the reader's to run.
    let retry = items::AutoRetry {
        triage: auto.auto_triage,
        analysis: auto.auto_analyze,
        triage_tries: AUTO_RETRIES,
        analysis_tries: AUTO_ANALYSIS_RETRIES,
        since: now() - topic.lookback_days.max(1) as i64 * 86_400,
        limit: AUTO_RETRY_ITEMS,
    };
    let again = core.db.call(move |c| items::unfinished(c, Some(tid), Some(retry))).await;
    let again: Vec<_> = again.unwrap_or_default().into_iter().filter(|(id, _)| !new_ids.contains(id)).collect();
    let failed_analysis = |e: &Option<String>| e.as_deref().is_some_and(items::is_analysis_error);
    let ids_where = |analysis: bool, on: bool| -> Vec<ItemId> {
        again.iter().filter(|(_, e)| on && failed_analysis(e) == analysis).map(|(id, _)| *id).collect()
    };
    let (retry_triage, retry_analysis) = (ids_where(false, auto.auto_triage), ids_where(true, auto.auto_analyze));
    if new_ids.is_empty() && retry_triage.is_empty() && retry_analysis.is_empty() {
        return Ok(report);
    }
    // New items and the ones scored late go on together: download, analysis, notification.
    let scored: Vec<ItemId> = new_ids.iter().chain(&retry_triage).copied().collect();

    // ---- AI client (only if needed)
    let client = if auto.auto_triage || auto.auto_analyze {
        match providers::active_client(core).await {
            Ok(c) => Some(c),
            Err(e) => {
                core.warn(Some(tid), format!("AI scoring skipped: {e:#}"));
                None
            }
        }
    } else {
        None
    };

    // ---- triage
    if let (true, Some(client)) = (auto.auto_triage, &client) {
        if cancelled(core, &mut report) {
            return Ok(report);
        }
        // Loaded once per scan so every item sees the same examples (and the prompt stays cacheable).
        let feedback = feedback_examples(core, tid).await;
        let feedback = &feedback;
        if !retry_triage.is_empty() {
            core.info(Some(tid), format!("Scoring {} item(s) that earlier scans left unscored.", retry_triage.len()));
        }
        report.triaged = ai_phase(core, topic, &scored, "triaging", |id| async move {
            triage_one(core, client, topic, feedback, id).await.is_ok()
        })
        .await;
    }

    // ---- download
    let mut fresh = load(core, &scored).await?;
    let to_download: Vec<Item> = fresh
        .iter()
        .filter(|it| it.pdf_url.is_some() && it.doc_path.is_none())
        .filter(|it| match auto.download_policy {
            DownloadPolicy::All => true,
            DownloadPolicy::Relevant => {
                it.triage.as_ref().map(|t| t.relevance >= auto.download_min_relevance).unwrap_or(false)
            }
            DownloadPolicy::Manual => false,
        })
        .cloned()
        .collect();
    if !to_download.is_empty() && !cancelled(core, &mut report) {
        core.status.scan_phase(tid, &topic.name, "downloading", to_download.len() as u32);
        report.downloaded = stream::iter(to_download)
            .map(|it| async move {
                if core.scheduler.is_cancelled() {
                    return false;
                }
                let ok = match docs::ensure(core, topic, &it).await {
                    Ok(p) => p.is_some(),
                    Err(e) => {
                        core.warn(Some(tid), format!("Download failed for \"{}\": {e:#}", it.title));
                        false
                    }
                };
                core.status.scan_tick();
                ok
            })
            .buffer_unordered(DOWNLOAD_CONCURRENCY)
            .filter(|ok| futures::future::ready(*ok))
            .count()
            .await;
        core.sink.items_changed(Some(tid));
        fresh = load(core, &scored).await?;
    }

    // ---- deep analysis
    if let (true, Some(client)) = (auto.auto_analyze, &client) {
        let candidates: Vec<ItemId> = fresh
            .iter()
            .filter(|it| it.analysis.is_none())
            .filter(|it| it.triage.as_ref().map(|t| t.value >= auto.analyze_min_value).unwrap_or(false))
            .map(|it| it.id)
            .chain(retry_analysis.iter().copied())
            .collect();
        if !candidates.is_empty() && !cancelled(core, &mut report) {
            let fetch_doc = auto.download_policy != DownloadPolicy::Manual;
            report.analyzed = ai_phase(core, topic, &candidates, "analyzing", |id| async move {
                analyze_one(core, client, topic, id, fetch_doc).await.is_ok()
            })
            .await;
        }
    }

    // ---- notify
    if cancelled(core, &mut report) {
        return Ok(report);
    }
    core.status.scan_phase(tid, &topic.name, "notifying", 0);
    // An analysis that worked this time may make an item worth a notification; channels that
    // already had the item are skipped.
    let to_notify: Vec<ItemId> = scored.iter().chain(&retry_analysis).copied().collect();
    dispatch::after_scan(core, topic, &to_notify).await;
    Ok(report)
}

async fn load(core: &Arc<Core>, ids: &[ItemId]) -> Result<Vec<Item>> {
    let ids = ids.to_vec();
    core.db.call(move |c| items::get_many(c, &ids)).await
}

/// Runs `work` for each id with the AI concurrency limit, tracking busy ids and progress.
/// Returns how many succeeded.
async fn ai_phase<'a, F, Fut>(core: &'a Arc<Core>, topic: &'a Topic, ids: &[ItemId], phase: &str, work: F) -> usize
where
    F: Fn(ItemId) -> Fut,
    Fut: std::future::Future<Output = bool>,
{
    let tid = topic.id;
    let ids = core.status.busy_add(ids);
    core.status.scan_phase(tid, &topic.name, phase, ids.len() as u32);
    let throttle = std::sync::Mutex::new(ChangeThrottle::new(Duration::from_millis(1500)));
    let concurrency = core.settings().ai_concurrency.max(1) as usize;
    let work = &work;
    let throttle_ref = &throttle;
    let ok = stream::iter(ids)
        .map(|id| async move {
            let ok = if core.scheduler.is_cancelled() { false } else { work(id).await };
            core.status.busy_remove(id);
            core.status.scan_tick();
            throttle_ref.lock().unwrap_or_else(|e| e.into_inner()).touch(core, Some(tid));
            ok
        })
        .buffer_unordered(concurrency)
        .filter(|ok| futures::future::ready(*ok))
        .count()
        .await;
    throttle.lock().unwrap_or_else(|e| e.into_inner()).flush(core, Some(tid));
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excluded_keywords_are_dropped() {
        let mk = |t: &str, a: &str| NewItem { title: t.into(), abstract_text: a.into(), ..Default::default() };
        let kept = drop_excluded(
            vec![mk("A crypto token launch", ""), mk("New CPU", "uses Blockchain"), mk("Plain", "nothing")],
            &["Crypto".into(), " blockchain ".into(), "".into()],
        );
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "Plain");
    }
}
