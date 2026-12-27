//! App core: storage, secrets, scan pipeline, scheduler, AI jobs, item questions, notification dispatch, export, Zotero.

mod app;
pub mod ask;
pub mod backup;
pub mod channel_ops;
pub mod console;
pub mod db;
pub mod dispatch;
pub mod docs;
pub mod export;
pub mod follow;
pub mod graph;
pub mod grouping;
pub mod item_ops;
pub mod jobs;
mod limiter;
pub mod ocr;
pub mod papers;
pub mod paths;
mod pdf_meta;
pub mod pipeline;
pub mod providers;
pub mod scheduler;
pub mod secrets;
pub mod source_keys;
pub mod status;
pub mod topic_ops;
pub mod updates;
pub mod zotero;

pub use app::{new_http, now, user_agent, Core, REPO_URL};

#[cfg(test)]
mod tests;
