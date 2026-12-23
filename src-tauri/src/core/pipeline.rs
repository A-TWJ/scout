//! One scan of one topic: collect → dedupe/insert → triage → download → analyze → notify.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use futures::stream::{self, StreamExt};

use super::app::{now, Core};
use super::db::{config, items, topics};
use super::jobs::{analyze_one, feedback_examples, triage_one, ChangeThrottle};
use super::{dispatch, docs, providers};

use crate::models::{DownloadPolicy, Item, ItemId, NewItem, SourceConfig, Topic, TopicId};
use crate::sources::{self, FetchCtx};

const FETCH_TIMEOUT: Duration = Duration::from_secs(180);
const DOWNLOAD_CONCURRENCY: usize = 3;
/// A scan tries an item's failed triage again while it has failed fewer times than this in a row.
const AUTO_RETRIES: u32 = 3;
/// The same for a failed deep analysis, which costs far more: one more go.
const AUTO_ANALYSIS_RETRIES: u32 = 2;
/// Unfinished items of earlier scans one scan takes on.
const AUTO_RETRY_ITEMS: u32 = 50;
/// How far back a scan reaches to catch up on what was published while Scout was not scanning.
const MAX_CATCH_UP_DAYS: i64 = 60;

/// Where the time up to which one source of a topic has been collected is kept. Per source:
/// one that is down for a while catches up on its own gap once it answers again.
fn covered_key(topic: TopicId, source: &str) -> String {
    format!("scan_covered:{topic}:{source}")
}

/// The earliest publication date a scan collects: the topic's look-back window, reaching
/// further back (to the day before the last scan that collected, `MAX_CATCH_UP_DAYS` at most)
/// when Scout was closed or offline for longer than the window.
pub fn collect_since(
    today: chrono::NaiveDate,
    lookback_days: u32,
    covered: Option<chrono::NaiveDate>,
) -> chrono::NaiveDate {
    let days = chrono::Duration::days;
    let window = today - days(lookback_days.max(1) as i64);
    match covered {
        Some(c) => window.min(c - days(1)).max(today - days(MAX_CATCH_UP_DAYS.max(lookback_days as i64))),
        None => window,
    }
}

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

/// Whether lowercase `hay` has lowercase `keyword` as a whole word or phrase. A plural ending
/// ("s", "es") still counts, and a keyword ending in `*` matches every word that starts with
/// it. A keyword without ASCII letters or digits matches anywhere: text in scripts that do not
/// put spaces between words cannot be split into words here.
pub fn has_keyword(hay: &str, keyword: &str) -> bool {
    let (word, any_ending) = match keyword.strip_suffix('*') {
        Some(stem) => (stem.trim_end(), true),
        None => (keyword, false),
    };
    if word.is_empty() {
        return false;
    }
    if !word.chars().any(|c| c.is_ascii_alphanumeric()) {
        return hay.contains(word);
    }
    let in_word = |c: char| c.is_alphanumeric();
    let ends_here = |rest: &str| !rest.starts_with(in_word);
    let mut from = 0;
    while let Some(at) = hay[from..].find(word) {
        let (start, end) = (from + at, from + at + word.len());
        let starts_ok = !word.starts_with(in_word) || !hay[..start].ends_with(in_word);
        let rest = &hay[end..];
        let ends_ok = any_ending
            || !word.ends_with(in_word)
            || ends_here(rest)
            || ["es", "s"].iter().any(|plural| rest.strip_prefix(plural).is_some_and(ends_here));
        if starts_ok && ends_ok {
            return true;
        }
        from = start + hay[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// Splits items into those kept and those dropped because their title or abstract has an
/// excluded keyword (see [`has_keyword`]; case-insensitive).
pub fn split_excluded(items: Vec<NewItem>, excluded: &[String]) -> (Vec<NewItem>, Vec<NewItem>) {
    let words: Vec<String> = excluded.iter().map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return (items, vec![]);
    }
    items.into_iter().partition(|it| {
        let hay = format!("{}\n{}", it.title, it.abstract_text).to_lowercase();
        !words.iter().any(|w| has_keyword(&hay, w))
    })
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

/// Asks every enabled source of the topic, all at once, for what was published since the date
/// `since` gives for it. `answered` is called as each one comes back. One result per source,
/// in the topic's order.
pub async fn collect(
    core: &Arc<Core>,
    topic: &Topic,
    since: impl Fn(&SourceConfig) -> chrono::NaiveDate,
    answered: impl Fn(),
) -> Vec<(SourceConfig, Result<Vec<NewItem>>)> {
    let settings = core.settings();
    let api_keys = super::source_keys::load(core).await;
    let keywords: Vec<String> = topic.keywords.iter().map(|k| k.trim().to_string()).filter(|k| !k.is_empty()).collect();
    let fetches = topic.sources.iter().filter(|s| s.enabled).map(|src| {
        let ctx = FetchCtx {
            http: core.http.clone(),
            since: since(src),
            max_results: topic.max_results_per_source.max(1),
            keywords: keywords.clone(),
            contact_email: Some(settings.contact_email.clone()).filter(|e| !e.is_empty()),
            api_keys: api_keys.clone(),
            // A topic being tested before it is saved has no id to log under.
            log: core.log_fn(Some(topic.id).filter(|id| *id != 0)),
        };
        let answered = &answered;
        async move {
            let ctx = &ctx;
            let r = match tokio::time::timeout(FETCH_TIMEOUT, sources::fetch(&src.kind, ctx, &src.params)).await {
                Ok(r) => r,
                Err(_) => Err(anyhow::anyhow!("timed out after {} s", FETCH_TIMEOUT.as_secs())),
            };
            answered();
            (src.clone(), r)
        }
    });
    futures::future::join_all(fetches).await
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

    // ---- collect
    let enabled = topic.sources.iter().filter(|s| s.enabled).count();
    if enabled == 0 {
        core.warn(Some(tid), "This topic has no enabled sources.");
        return Ok(report);
    }
    core.status.scan_phase(tid, &topic.name, "collecting", enabled as u32);
    let began = now();
    // Up to when each source has been collected. A source without a record of its own (a topic
    // last scanned by an earlier version, a source just added) goes by the topic's last scan.
    let ids: Vec<String> = topic.sources.iter().filter(|s| s.enabled).map(|s| s.id.clone()).collect();
    let covered: HashMap<String, i64> = core
        .db
        .call(move |c| {
            let mut found = HashMap::new();
            for id in ids {
                if let Some(ts) = config::get_meta(c, &covered_key(tid, &id))?.and_then(|v| v.parse().ok()) {
                    found.insert(id, ts);
                }
            }
            Ok(found)
        })
        .await
        .unwrap_or_default();
    let day = |ts: i64| chrono::DateTime::from_timestamp(ts, 0).map(|t| t.with_timezone(&chrono::Local).date_naive());
    let today = chrono::Local::now().date_naive();
    let since = |src: &SourceConfig| {
        let covered = covered.get(&src.id).copied().or(topic.last_scan).and_then(day);
        collect_since(today, topic.lookback_days, covered)
    };
    let earliest = topic.sources.iter().filter(|s| s.enabled).map(since).min();
    if let Some(from) = earliest.filter(|d| *d < collect_since(today, topic.lookback_days, None)) {
        core.info(
            Some(tid),
            format!("Catching up: collecting what was published since {from}, when this topic was last scanned."),
        );
    }
    let mut collected: Vec<NewItem> = vec![];
    let mut answered: Vec<String> = vec![];
    for (src, r) in collect(core, topic, since, || core.status.scan_tick()).await {
        let label = if src.label.is_empty() { &src.kind } else { &src.label };
        match r {
            Ok(list) => {
                core.info(Some(tid), format!("{label}: {} item(s)", list.len()));
                collected.extend(list);
                answered.push(src.id);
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

    let (kept, dropped) = split_excluded(collected, &topic.excluded_keywords);
    if !dropped.is_empty() {
        let titles: Vec<String> = dropped.iter().take(5).map(|d| format!("\"{}\"", d.title.trim())).collect();
        let more = if dropped.len() > titles.len() { ", …" } else { "" };
        core.info(
            Some(tid),
            format!("{} item(s) dropped by excluded keywords: {}{more}", dropped.len(), titles.join(", ")),
        );
    }
    // Copies of the same work from other sources are linked to their primary here; only the
    // new primaries go on to triage, analysis and notification.
    let inserted = core
        .db
        .call(move |c| {
            let inserted = items::insert_new(c, tid, &kept, now())?;
            // What the sources that answered had up to now is in: their next scan starts from here.
            for id in answered {
                config::set_meta(c, &covered_key(tid, &id), &began.to_string())?;
            }
            Ok(inserted)
        })
        .await?;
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

    // ---- AI clients (only if needed): one for triage, one for deep analysis
    let allowed = match auto.auto_triage || auto.auto_analyze {
        true => providers::scans_may_spend(core).await,
        false => Ok(()),
    };
    let client_for = |wanted: bool, job: providers::Job, what: &'static str| {
        let allowed = allowed.as_ref().map_err(|e| anyhow::anyhow!("{e:#}"));
        async move {
            if !wanted {
                return None;
            }
            let client = match allowed {
                Ok(()) => providers::client(core, job).await,
                Err(e) => Err(e),
            };
            client.map_err(|e| core.warn(Some(tid), format!("{what} skipped: {e:#}"))).ok()
        }
    };
    let triage_client = client_for(auto.auto_triage, providers::Job::Triage, "AI scoring").await;
    let deep_client = client_for(auto.auto_analyze, providers::Job::Deep, "Deep analysis").await;

    // ---- triage
    if let Some(client) = &triage_client {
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
    // The triage above may have used up the budget: the costly part is asked about again.
    let deep_client = match &deep_client {
        Some(_) if auto.auto_triage => match providers::scans_may_spend(core).await {
            Ok(()) => deep_client,
            Err(e) => {
                core.warn(Some(tid), format!("Deep analysis skipped: {e:#}"));
                None
            }
        },
        _ => deep_client,
    };
    if let Some(client) = &deep_client {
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
        let (kept, _) = split_excluded(
            vec![mk("A crypto token launch", ""), mk("New CPU", "uses Blockchain"), mk("Plain", "nothing")],
            &["Crypto".into(), " blockchain ".into(), "".into()],
        );
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "Plain");
    }

    #[test]
    fn excluded_keywords_match_whole_words() {
        let hit = |hay: &str, word: &str| has_keyword(&hay.to_lowercase(), &word.to_lowercase());
        assert!(hit("A crypto token", "crypto"));
        assert!(hit("Crypto: a survey", "crypto"));
        assert!(!hit("Applied cryptography", "crypto"), "not inside a longer word");
        assert!(!hit("Microcrypto", "crypto"));
        assert!(hit("Two blockchains compared", "blockchain"), "plural");
        assert!(hit("Sandboxes in practice", "sandbox"), "plural with es");
        assert!(!hit("Blockchainers", "blockchain"));
        assert!(hit("Applied cryptography", "crypto*"), "a trailing * matches word beginnings");
        assert!(!hit("Microcrypto", "crypto*"));
        assert!(hit("The state of machine learning today", "machine learning"), "phrases");
        assert!(!hit("machine learnings", "machine learn"));
        assert!(hit("Uses C++ and Rust", "c++"), "symbols at the edge need no word boundary");
        assert!(hit("新しい暗号資産の研究", "暗号資産"), "no word boundaries in such scripts");
        assert!(!hit("anything", "*"));
        let mk = |t: &str| NewItem { title: t.into(), ..Default::default() };
        let (kept, dropped) = split_excluded(vec![mk("Cryptography"), mk("Crypto news")], &["crypto".into()]);
        assert_eq!((kept.len(), dropped.len()), (1, 1));
        assert_eq!(dropped[0].title, "Crypto news");
    }

    #[test]
    fn scans_catch_up_after_a_gap() {
        let d = |s: &str| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        let today = d("2026-03-20");
        assert_eq!(collect_since(today, 2, None), d("2026-03-18"), "first scan: the look-back window");
        assert_eq!(collect_since(today, 2, Some(d("2026-03-20"))), d("2026-03-18"), "scanned today");
        assert_eq!(collect_since(today, 2, Some(d("2026-03-10"))), d("2026-03-09"), "closed for ten days");
        assert_eq!(collect_since(today, 2, Some(d("2025-01-01"))), d("2026-01-19"), "at most 60 days");
        assert_eq!(collect_since(today, 90, Some(d("2025-01-01"))), d("2025-12-20"), "never less than the window");
    }
}
