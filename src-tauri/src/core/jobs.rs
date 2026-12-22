//! AI work on items: one-item triage/analysis (shared with the scan pipeline) and the
//! queue behind the `triage_items` / `analyze_items` commands.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use futures::stream::{self, StreamExt};

use super::app::{now, Core};
use super::db::{items, topics};
use super::{dispatch, docs, providers};
use crate::ai::{self, AiClient};
use crate::models::{FeedbackExample, Item, ItemId, Topic, TopicId};

pub(super) const TRIAGE_TIMEOUT: Duration = Duration::from_secs(180);
/// Most recent liked and disliked items (each) shown to triage as calibration.
pub const TRIAGE_FEEDBACK_EXAMPLES: usize = 8;
const ANALYZE_TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobKind {
    Triage,
    Analyze,
}

impl JobKind {
    pub fn phase(self) -> &'static str {
        match self {
            JobKind::Triage => "triaging",
            JobKind::Analyze => "analyzing",
        }
    }

    /// What the work is called in logs and at the start of an item's stored error
    /// ("Analysis failed: …"), which is how a retry knows what to run again.
    pub fn noun(self) -> &'static str {
        match self {
            JobKind::Triage => "Triage",
            JobKind::Analyze => "Analysis",
        }
    }

    /// The work that left this error on an item.
    fn of_error(error: &str) -> JobKind {
        if error.starts_with(JobKind::Analyze.noun()) {
            JobKind::Analyze
        } else {
            JobKind::Triage
        }
    }
}

fn short_title(item: &Item) -> String {
    let t: String = item.title.chars().take(80).collect();
    if t.len() < item.title.len() {
        format!("{t}…")
    } else {
        t
    }
}

async fn store_error(core: &Arc<Core>, item: &Item, kind: JobKind, err: &anyhow::Error) {
    let msg = format!("{} failed: {err:#}", kind.noun());
    let id = item.id;
    let stored = msg.clone();
    let _ = core.db.call(move |c| items::set_error(c, id, Some(&stored))).await;
    core.error(Some(item.topic_id), format!("{msg} ({})", short_title(item)));
}

/// The topic's rated examples for triage calibration. Empty on error: feedback is optional.
pub async fn feedback_examples(core: &Arc<Core>, topic_id: TopicId) -> Vec<FeedbackExample> {
    core.db.call(move |c| items::feedback_examples(c, topic_id, TRIAGE_FEEDBACK_EXAMPLES)).await.unwrap_or_default()
}

/// Triage one item, waiting for an AI slot. Saves the result or the error.
/// `feedback` must belong to `topic` (see [`feedback_examples`]).
pub async fn triage_one(
    core: &Arc<Core>,
    client: &AiClient,
    topic: &Topic,
    feedback: &[FeedbackExample],
    id: ItemId,
) -> Result<Item> {
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let _permit = core.ai_limit.acquire().await;
    let res = match tokio::time::timeout(TRIAGE_TIMEOUT, ai::triage(client, topic, feedback, &item)).await {
        Ok(r) => r,
        Err(_) => Err(anyhow::anyhow!("no answer within {} s", TRIAGE_TIMEOUT.as_secs())),
    };
    match res {
        Ok(t) => {
            providers::record_usage(core, Some(topic.id), &client.config, "triage", &t.usage).await;
            core.db.call(move |c| items::save_triage(c, id, &t)).await
        }
        Err(e) => {
            store_error(core, &item, JobKind::Triage, &e).await;
            Err(e)
        }
    }
}

/// Deep analysis of one item. With `fetch_doc`, the document is downloaded first if missing.
pub async fn analyze_one(
    core: &Arc<Core>,
    client: &AiClient,
    topic: &Topic,
    id: ItemId,
    fetch_doc: bool,
) -> Result<Item> {
    let item = core.db.call(move |c| items::require(c, id)).await?;
    let doc = if fetch_doc {
        match docs::ensure(core, topic, &item).await {
            Ok(p) => p,
            Err(e) => {
                core.warn(Some(topic.id), format!("Document download failed, analyzing the abstract: {e:#}"));
                None
            }
        }
    } else {
        item.doc_path.as_ref().map(std::path::PathBuf::from).filter(|p| p.is_file())
    };
    let _permit = core.ai_limit.acquire().await;
    let res = match tokio::time::timeout(ANALYZE_TIMEOUT, ai::analyze(client, topic, &item, doc.as_deref())).await {
        Ok(r) => r,
        Err(_) => Err(anyhow::anyhow!("no answer within {} s", ANALYZE_TIMEOUT.as_secs())),
    };
    match res {
        Ok(a) => {
            providers::record_usage(core, Some(topic.id), &client.config, "analyze", &a.usage).await;
            core.db.call(move |c| items::save_analysis(c, id, &a, now())).await
        }
        Err(e) => {
            store_error(core, &item, JobKind::Analyze, &e).await;
            Err(e)
        }
    }
}

/// Emits `items-changed` at most every `every`, plus a final flush.
pub struct ChangeThrottle {
    last: Instant,
    every: Duration,
    dirty: bool,
}

impl ChangeThrottle {
    pub fn new(every: Duration) -> Self {
        Self { last: Instant::now(), every, dirty: false }
    }

    pub fn touch(&mut self, core: &Core, topic: Option<TopicId>) {
        self.dirty = true;
        if self.last.elapsed() >= self.every {
            self.flush(core, topic);
        }
    }

    pub fn flush(&mut self, core: &Core, topic: Option<TopicId>) {
        if self.dirty {
            core.sink.items_changed(topic);
            self.dirty = false;
            self.last = Instant::now();
        }
    }
}

/// Queues AI work for these items. Fails fast when no provider is usable.
pub async fn enqueue(core: &Arc<Core>, kind: JobKind, ids: Vec<ItemId>) -> Result<()> {
    let client = providers::active_client(core).await?;
    let ids = core.status.busy_add(&ids);
    if ids.is_empty() {
        return Ok(());
    }
    core.status.jobs_added(kind.phase(), ids.len() as u32);
    let generation = core.jobs_generation();
    let core = core.clone();
    tokio::spawn(async move {
        run_jobs(&core, &client, kind, ids, generation).await;
    });
    Ok(())
}

/// Runs the triage or the analysis again for every item it last failed on (archived ones
/// aside), in one topic or in all. Returns how many items that is.
pub async fn retry_failed(core: &Arc<Core>, topic_id: Option<TopicId>) -> Result<usize> {
    let failed = core.db.call(move |c| items::failed(c, topic_id)).await?;
    let ids = |kind| -> Vec<ItemId> {
        failed.iter().filter(|(_, e)| JobKind::of_error(e) == kind).map(|(id, _)| *id).collect()
    };
    for kind in [JobKind::Triage, JobKind::Analyze] {
        let ids = ids(kind);
        if !ids.is_empty() {
            enqueue(core, kind, ids).await?;
        }
    }
    Ok(failed.len())
}

/// Each topic with its feedback examples (empty for analysis).
type TopicMap = HashMap<TopicId, (Topic, Vec<FeedbackExample>)>;

async fn run_jobs(core: &Arc<Core>, client: &AiClient, kind: JobKind, ids: Vec<ItemId>, generation: u64) {
    let ids2 = ids.clone();
    let loaded: Result<(Vec<Item>, TopicMap)> = core
        .db
        .call(move |c| {
            let list = items::get_many(c, &ids2)?;
            let mut t = HashMap::new();
            for it in &list {
                if let std::collections::hash_map::Entry::Vacant(e) = t.entry(it.topic_id) {
                    if let Some(topic) = topics::get(c, it.topic_id)? {
                        let feedback = match kind {
                            JobKind::Triage => items::feedback_examples(c, topic.id, TRIAGE_FEEDBACK_EXAMPLES)?,
                            JobKind::Analyze => vec![],
                        };
                        e.insert((topic, feedback));
                    }
                }
            }
            Ok((list, t))
        })
        .await;
    let (list, topic_map) = match loaded {
        Ok(v) => v,
        Err(e) => {
            core.error(None, format!("cannot load items: {e:#}"));
            for id in ids {
                core.status.busy_remove(id);
                core.status.job_done();
            }
            return;
        }
    };
    // Ids that vanished (deleted meanwhile) are released right away.
    for id in ids.iter().filter(|id| !list.iter().any(|it| it.id == **id)) {
        core.status.busy_remove(*id);
        core.status.job_done();
    }

    let throttle = std::sync::Mutex::new(ChangeThrottle::new(Duration::from_millis(1500)));
    let concurrency = core.settings().ai_concurrency.max(1) as usize;
    let results: Vec<(TopicId, ItemId, bool)> = stream::iter(list)
        .map(|item| {
            let topic_map = &topic_map;
            let throttle = &throttle;
            async move {
                let id = item.id;
                let ok = match topic_map.get(&item.topic_id) {
                    Some((topic, feedback)) if core.jobs_generation() == generation => {
                        let r = match kind {
                            JobKind::Triage => triage_one(core, client, topic, feedback, id).await,
                            JobKind::Analyze => analyze_one(core, client, topic, id, true).await,
                        };
                        r.is_ok()
                    }
                    _ => false,
                };
                core.status.busy_remove(id);
                core.status.job_done();
                throttle.lock().unwrap_or_else(|e| e.into_inner()).touch(core, None);
                (item.topic_id, id, ok)
            }
        })
        .buffer_unordered(concurrency)
        .collect()
        .await;
    throttle.lock().unwrap_or_else(|e| e.into_inner()).flush(core, None);

    let ok = results.iter().filter(|r| r.2).count();
    let failed = results.len() - ok;
    let what = kind.noun();
    if failed > 0 {
        core.warn(None, format!("{what} finished: {ok} done, {failed} failed."));
    } else if ok > 0 {
        core.info(None, format!("{what} finished for {ok} item(s)."));
    }

    let mut by_topic: HashMap<TopicId, Vec<ItemId>> = HashMap::new();
    for (t, id, ok) in results {
        if ok {
            by_topic.entry(t).or_default().push(id);
        }
    }
    for (topic_id, ids) in by_topic {
        dispatch::on_scored(core, topic_id, &ids).await;
    }
}
