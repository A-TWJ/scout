//! Live scan/AI status shared with the UI through `scout://scan-status` and `scout://busy-items`.

use std::collections::BTreeSet;
use std::sync::Mutex;

use crate::events::Sink;
use crate::models::{ItemId, ScanStatus, TopicId};

#[derive(Default)]
struct Inner {
    scan: Option<ScanProgress>,
    jobs_phase: String,
    jobs_done: u32,
    jobs_total: u32,
    busy: BTreeSet<ItemId>,
    next_scan_at: Option<i64>,
}

struct ScanProgress {
    topic_id: TopicId,
    topic_name: String,
    phase: String,
    done: u32,
    total: u32,
}

pub struct StatusHub {
    inner: Mutex<Inner>,
    sink: Sink,
}

impl StatusHub {
    pub fn new(sink: Sink) -> Self {
        Self { inner: Mutex::new(Inner::default()), sink }
    }

    fn update<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        let (r, snap) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let r = f(&mut g);
            (r, snapshot(&g))
        };
        self.sink.scan_status(&snap);
        r
    }

    pub fn snapshot(&self) -> ScanStatus {
        snapshot(&self.inner.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn scan_phase(&self, topic_id: TopicId, topic_name: &str, phase: &str, total: u32) {
        self.update(|i| {
            i.scan = Some(ScanProgress {
                topic_id,
                topic_name: topic_name.to_string(),
                phase: phase.to_string(),
                done: 0,
                total,
            })
        });
    }

    pub fn scan_tick(&self) {
        self.update(|i| {
            if let Some(s) = &mut i.scan {
                s.done += 1;
                s.total = s.total.max(s.done);
            }
        });
    }

    pub fn scan_finished(&self) {
        self.update(|i| i.scan = None);
    }

    pub fn scan_topic(&self) -> Option<TopicId> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).scan.as_ref().map(|s| s.topic_id)
    }

    pub fn jobs_added(&self, phase: &str, n: u32) {
        self.update(|i| {
            if i.jobs_total == i.jobs_done {
                i.jobs_total = 0;
                i.jobs_done = 0;
            }
            i.jobs_phase = phase.to_string();
            i.jobs_total += n;
        });
    }

    pub fn job_done(&self) {
        self.update(|i| {
            i.jobs_done = (i.jobs_done + 1).min(i.jobs_total);
            if i.jobs_done == i.jobs_total {
                i.jobs_done = 0;
                i.jobs_total = 0;
            }
        });
    }

    /// Marks items busy; returns the ones that were not busy already.
    pub fn busy_add(&self, ids: &[ItemId]) -> Vec<ItemId> {
        let (added, all) = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let added: Vec<ItemId> = ids.iter().copied().filter(|id| g.busy.insert(*id)).collect();
            (added, g.busy.iter().copied().collect::<Vec<_>>())
        };
        if !added.is_empty() {
            self.sink.busy_items(&all);
        }
        added
    }

    pub fn busy_remove(&self, id: ItemId) {
        let all = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !g.busy.remove(&id) {
                return;
            }
            g.busy.iter().copied().collect::<Vec<_>>()
        };
        self.sink.busy_items(&all);
    }

    pub fn set_next_scan(&self, at: Option<i64>) {
        let changed = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let changed = g.next_scan_at != at;
            g.next_scan_at = at;
            changed
        };
        if changed {
            self.sink.scan_status(&self.snapshot());
        }
    }
}

fn snapshot(i: &Inner) -> ScanStatus {
    let busy_items = i.busy.iter().copied().collect();
    match &i.scan {
        Some(s) => ScanStatus {
            running: true,
            topic_id: Some(s.topic_id),
            topic_name: s.topic_name.clone(),
            phase: s.phase.clone(),
            done: s.done,
            total: s.total,
            busy_items,
            next_scan_at: i.next_scan_at,
        },
        None if i.jobs_total > 0 => ScanStatus {
            running: true,
            topic_id: None,
            topic_name: String::new(),
            phase: i.jobs_phase.clone(),
            done: i.jobs_done,
            total: i.jobs_total,
            busy_items,
            next_scan_at: i.next_scan_at,
        },
        None => ScanStatus { phase: "idle".into(), busy_items, next_scan_at: i.next_scan_at, ..Default::default() },
    }
}
