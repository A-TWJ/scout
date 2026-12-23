//! Background scheduling: due scans (one at a time, queued), manual "scan now",
//! stop, pause, and the minute tick that flushes digests and held-back notifications.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, Result};
use tokio::sync::Notify;

use super::app::{now, Core};
use super::db::{config, topics};
use super::{dispatch, pipeline};
use crate::models::{Topic, TopicId};

pub const META_PAUSED: &str = "scheduler_paused";
const TICK: Duration = Duration::from_secs(30);
const STARTUP_DELAY: Duration = Duration::from_secs(5);
const FLUSH_EVERY: Duration = Duration::from_secs(60);

pub struct Scheduler {
    queue: Mutex<VecDeque<TopicId>>,
    wake: Notify,
    cancel: AtomicBool,
    paused: AtomicBool,
    started: AtomicBool,
}

impl Scheduler {
    pub fn new(paused: bool) -> Self {
        Self {
            queue: Mutex::new(VecDeque::new()),
            wake: Notify::new(),
            cancel: AtomicBool::new(false),
            paused: AtomicBool::new(paused),
            started: AtomicBool::new(false),
        }
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::SeqCst)
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, VecDeque<TopicId>> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds a topic unless it is already queued. Returns whether it was added.
    fn push(&self, id: TopicId) -> bool {
        let mut q = self.queue();
        if q.contains(&id) {
            return false;
        }
        q.push_back(id);
        true
    }

    fn pop(&self) -> Option<TopicId> {
        self.queue().pop_front()
    }

    pub fn wake(&self) {
        self.wake.notify_one();
    }
}

/// When a topic is next due (Unix seconds); never-scanned topics are due now.
pub fn due_at(t: &Topic) -> i64 {
    t.last_scan
        .map(|ls| ls + t.scan_interval_minutes.max(crate::models::MIN_SCAN_INTERVAL_MINUTES) as i64 * 60)
        .unwrap_or(0)
}

fn next_scan_at(topics: &[Topic], now: i64) -> Option<i64> {
    topics.iter().filter(|t| t.enabled).map(|t| due_at(t).max(now)).min()
}

/// Starts the background tasks. Must be called inside a tokio runtime; idempotent.
pub fn start(core: &Arc<Core>) {
    if core.scheduler.started.swap(true, Ordering::SeqCst) {
        return;
    }
    let c = core.clone();
    tokio::spawn(async move { scan_loop(c).await });
    let c = core.clone();
    tokio::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        let mut iv = tokio::time::interval(FLUSH_EVERY);
        loop {
            iv.tick().await;
            dispatch::flush_due(&c).await;
        }
    });
}

async fn scan_loop(core: Arc<Core>) {
    tokio::time::sleep(STARTUP_DELAY).await;
    loop {
        if !core.scheduler.is_paused() {
            enqueue_due(&core).await;
        }
        while let Some(id) = core.scheduler.pop() {
            core.scheduler.cancel.store(false, Ordering::SeqCst);
            refresh_next(&core).await;
            // Errors are logged by the pipeline; the loop keeps going.
            let _ = pipeline::scan_topic(&core, id).await;
        }
        refresh_next(&core).await;
        tokio::select! {
            _ = tokio::time::sleep(TICK) => {}
            _ = core.scheduler.wake.notified() => {}
        }
    }
}

async fn enqueue_due(core: &Arc<Core>) {
    let list = match core.db.call(|c| topics::list(c)).await {
        Ok(l) => l,
        Err(e) => {
            core.error(None, format!("cannot load topics: {e:#}"));
            return;
        }
    };
    let t = now();
    for topic in list.iter().filter(|x| x.enabled && due_at(x) <= t) {
        core.scheduler.push(topic.id);
    }
}

/// Recomputes `ScanStatus.next_scan_at` (None while paused or with no enabled topic).
pub async fn refresh_next(core: &Arc<Core>) {
    let next = if core.scheduler.is_paused() {
        None
    } else {
        match core.db.call(|c| topics::list(c)).await {
            Ok(l) => next_scan_at(&l, now()),
            Err(_) => return,
        }
    };
    core.status.set_next_scan(next);
}

fn queue_unless_running(core: &Core, id: TopicId) {
    if core.status.scan_topic() != Some(id) {
        core.scheduler.push(id);
    }
}

/// Queues a scan of one topic, or of every enabled topic.
pub async fn scan_now(core: &Arc<Core>, topic: Option<TopicId>) -> Result<()> {
    match topic {
        Some(id) => {
            let Some(topic) = core.db.call(move |c| topics::get(c, id)).await? else {
                return Err(anyhow!("Topic not found."));
            };
            if topic.is_library() {
                return Err(anyhow!("{} has nothing to scan: scans fetch new items for topics.", topic.name));
            }
            queue_unless_running(core, id);
        }
        None => {
            let list = core.db.call(|c| topics::list(c)).await?;
            let enabled: Vec<_> = list.iter().filter(|t| t.enabled).collect();
            if enabled.is_empty() {
                return Err(anyhow!("There is no enabled topic to scan."));
            }
            for t in enabled {
                queue_unless_running(core, t.id);
            }
        }
    }
    core.scheduler.wake();
    Ok(())
}

/// Stops the running scan, clears the queue and cancels queued AI jobs.
pub fn stop(core: &Core) {
    core.scheduler.queue().clear();
    core.scheduler.cancel.store(true, Ordering::SeqCst);
    core.cancel_jobs();
    core.info(None, "Stopping…");
}

pub async fn set_paused(core: &Arc<Core>, paused: bool) -> Result<()> {
    core.scheduler.paused.store(paused, Ordering::SeqCst);
    core.status.set_paused(paused);
    core.db.call(move |c| config::set_meta(c, META_PAUSED, if paused { "1" } else { "0" })).await?;
    core.info(None, if paused { "Scheduled scans paused." } else { "Scheduled scans resumed." });
    refresh_next(core).await;
    core.scheduler.wake();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_and_next() {
        let t = |id, enabled, last: Option<i64>, mins| Topic {
            id,
            enabled,
            last_scan: last,
            scan_interval_minutes: mins,
            ..Default::default()
        };
        assert_eq!(due_at(&t(1, true, None, 60)), 0);
        assert_eq!(due_at(&t(1, true, Some(1000), 60)), 1000 + 3600);
        let list = vec![t(1, true, Some(1000), 60), t(2, false, None, 60), t(3, true, Some(2000), 10)];
        assert_eq!(next_scan_at(&list, 0), Some(2900)); // 10 min is raised to the 15 min minimum
        assert_eq!(next_scan_at(&list, 3000), Some(3000)); // overdue -> now
        assert_eq!(next_scan_at(&[], 0), None);
    }
}
