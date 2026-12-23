//! Headless mode: an `EventSink` that prints to stdout, and the CLI subcommands.

use std::io::Write;
use std::sync::{Arc, Mutex};

use anyhow::{anyhow, Result};

use super::app::Core;
use super::db::topics;
use super::paths::Paths;
use super::{dispatch, pipeline};
use crate::events::EventSink;
use crate::models::{ItemId, LogEntry, ScanStatus, TopicId};

#[derive(Default)]
pub struct StdoutSink {
    last_phase: Mutex<String>,
}

impl EventSink for StdoutSink {
    fn log(&self, e: LogEntry) {
        let ts = chrono::DateTime::from_timestamp_millis(e.ts)
            .map(|t| t.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
            .unwrap_or_default();
        let level = match e.level.as_str() {
            "error" => "ERROR ",
            "warn" => "WARN  ",
            _ => "",
        };
        let line = format!("{ts} {level}{}", e.message);
        if e.level == "error" {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
        let _ = std::io::stdout().flush();
    }

    fn items_changed(&self, _topic_id: Option<TopicId>) {}

    fn scan_status(&self, s: &ScanStatus) {
        if !s.running {
            return;
        }
        let key = format!("{}:{}", s.topic_name, s.phase);
        let mut last = self.last_phase.lock().unwrap_or_else(|e| e.into_inner());
        if *last != key {
            println!("  [{}] {}…", s.topic_name, s.phase);
            *last = key;
        }
    }

    fn busy_items(&self, _ids: &[ItemId]) {}

    fn desktop_notify(&self, _title: &str, _body: &str) {}

    fn shows_desktop_notifications(&self) -> bool {
        false
    }
}

fn open_core() -> Result<Arc<Core>> {
    Core::open(Paths::resolve()?, Arc::new(StdoutSink::default()))
}

/// `scout scan [--topic <id>]`. Returns the process exit code.
pub async fn scan(topic: Option<TopicId>) -> Result<i32> {
    let core = open_core()?;
    let ids: Vec<TopicId> = match topic {
        Some(id) => {
            // "My papers" has an id but is no topic: it has nothing to scan.
            let found = core.db.call(move |c| topics::get(c, id)).await?;
            if !found.is_some_and(|t| !t.is_library()) {
                return Err(anyhow!("No topic with id {id}."));
            }
            vec![id]
        }
        None => {
            let list = core.db.call(|c| topics::list(c)).await?;
            list.into_iter().filter(|t| t.enabled).map(|t| t.id).collect()
        }
    };
    if ids.is_empty() {
        println!("No enabled topics. Create one in the Scout app first.");
        return Ok(0);
    }
    let mut failed = 0;
    for id in ids {
        if pipeline::scan_topic(&core, id).await.is_err() {
            failed += 1;
        }
    }
    // Without the app running nothing else sends the digests that are due and what quiet
    // hours or the hourly limit held back.
    dispatch::flush_due(&core).await;
    Ok(if failed > 0 { 1 } else { 0 })
}

/// `scout backup <file> [--no-documents]`.
pub async fn backup(file: std::path::PathBuf, with_documents: bool) -> Result<()> {
    let core = open_core()?;
    let info = super::backup::create(&core, file, with_documents).await?;
    println!("{} ({:.1} MB)", info.path, info.bytes as f64 / 1_048_576.0);
    Ok(())
}

/// `scout topics`.
pub fn list_topics() -> Result<()> {
    let core = open_core()?;
    let list = core.db.with(|c| topics::list(c))?;
    if list.is_empty() {
        println!("No topics yet.");
        return Ok(());
    }
    println!("{:>4}  {:<8} {:<20} NAME", "ID", "ENABLED", "LAST SCAN");
    for t in list {
        let last = t
            .last_scan
            .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
            .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "never".into());
        println!("{:>4}  {:<8} {:<20} {}", t.id, if t.enabled { "yes" } else { "no" }, last, t.name);
    }
    Ok(())
}
