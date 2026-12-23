//! How background work reports to the UI (or to stdout in CLI mode).

use std::sync::Arc;

use crate::models::{GraphScores, ItemId, LogEntry, ScanStatus, TopicId};

pub trait EventSink: Send + Sync {
    fn log(&self, entry: LogEntry);
    /// Items of a topic were inserted or changed (None = any topic).
    fn items_changed(&self, topic_id: Option<TopicId>);
    fn scan_status(&self, status: &ScanStatus);
    /// Item ids with AI work in flight.
    fn busy_items(&self, ids: &[ItemId]);
    /// Show a native desktop notification. No-op in CLI mode.
    fn desktop_notify(&self, title: &str, body: &str);
    /// Whether `desktop_notify` shows anything. Not on the command line.
    fn shows_desktop_notifications(&self) -> bool {
        true
    }
    /// Scores of citation graph papers as they arrive. Only the UI shows them.
    fn graph_scores(&self, _scores: &GraphScores) {}
}

pub type Sink = Arc<dyn EventSink>;

/// Convenience logger closure handed to sources and AI code.
pub type LogFn = Arc<dyn Fn(String) + Send + Sync>;

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub fn log_entry(level: &str, topic_id: Option<TopicId>, message: impl Into<String>) -> LogEntry {
    LogEntry { ts: now_ms(), level: level.into(), topic_id, message: message.into() }
}
