//! The shared application core: everything a command, the scheduler or the CLI needs.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use anyhow::Result;

use super::db::{config, logs, Db};
use super::limiter::AiLimiter;
use super::paths::{sanitize, Paths};
use super::providers;
use super::scheduler::Scheduler;
use super::secrets::Secrets;
use super::status::StatusHub;
use crate::events::{log_entry, LogFn, Sink};
use crate::models::{LogEntry, Settings, Topic, TopicId};

pub const REPO_URL: &str = "https://github.com/A-TWJ/scout";

pub struct Core {
    pub db: Db,
    pub secrets: Secrets,
    pub http: reqwest::Client,
    pub sink: Sink,
    pub paths: Paths,
    pub status: StatusHub,
    pub ai_limit: AiLimiter,
    pub scheduler: Scheduler,
    settings: RwLock<Settings>,
    log_count: AtomicU32,
    jobs_generation: AtomicU64,
}

pub fn user_agent() -> String {
    format!("Scout/{} (+{REPO_URL})", env!("CARGO_PKG_VERSION"))
}

pub fn new_http() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .user_agent(user_agent())
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()?)
}

fn write_log(db: &Db, sink: &Sink, entry: LogEntry) {
    if let Err(e) = db.with(|c| logs::insert(c, &entry)) {
        eprintln!("cannot write log entry: {e:#}");
    }
    sink.log(entry);
}

impl Core {
    pub fn open(paths: Paths, sink: Sink) -> Result<Arc<Core>> {
        // A backup the reader asked to restore takes the place of the data before it is opened.
        let restored = super::backup::apply_pending(&paths);
        let db = Db::open(&paths.db_file())?;
        let (wdb, wsink) = (db.clone(), sink.clone());
        let secrets =
            Secrets::new(db.clone(), Box::new(move |msg| write_log(&wdb, &wsink, log_entry("warn", None, msg))));
        let core = Self::build(db, secrets, paths, sink)?;
        match restored {
            Some(Ok(note)) => core.info(None, note),
            Some(Err(note)) => core.error(None, note),
            None => {}
        }
        super::backup::after_restore(&core);
        Ok(core)
    }

    /// In-memory database and no keychain. For tests.
    pub fn open_in_memory(sink: Sink) -> Result<Arc<Core>> {
        let db = Db::open_in_memory()?;
        let secrets = Secrets::without_keychain(db.clone());
        Self::build(db, secrets, Paths::at(&std::env::temp_dir().join("scout-test")), sink)
    }

    fn build(db: Db, secrets: Secrets, paths: Paths, sink: Sink) -> Result<Arc<Core>> {
        let settings = db.with(|c| config::load_settings(c))?;
        let paused = db.with(|c| config::get_meta(c, super::scheduler::META_PAUSED))?.as_deref() == Some("1");
        let month = db.with(|c| super::db::usage::month_cost(c)).unwrap_or(0.0);
        let core = Arc::new(Core {
            http: new_http()?,
            status: StatusHub::new(sink.clone(), paused, month),
            ai_limit: AiLimiter::new(settings.ai_concurrency as usize),
            scheduler: Scheduler::new(paused),
            settings: RwLock::new(settings),
            log_count: AtomicU32::new(0),
            jobs_generation: AtomicU64::new(0),
            db,
            secrets,
            sink,
            paths,
        });
        providers::seed_defaults(&core)?;
        super::channel_ops::seed_defaults(&core)?;
        Ok(core)
    }

    pub fn settings(&self) -> Settings {
        self.settings.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn save_settings(&self, mut s: Settings) -> Result<Settings> {
        s.ai_concurrency = s.ai_concurrency.clamp(1, 16);
        s.download_dir = s.download_dir.trim().to_string();
        s.contact_email = s.contact_email.trim().to_string();
        if s.monthly_budget_usd.is_nan() || s.monthly_budget_usd < 0.0 {
            s.monthly_budget_usd = 0.0;
        }
        // "The same as everything else" is stored as no choice at all.
        if s.triage_provider
            .as_deref()
            .is_some_and(|id| id.trim().is_empty() || Some(id) == s.active_provider.as_deref())
        {
            s.triage_provider = None;
        }
        self.db.with(|c| config::save_settings(c, &s))?;
        self.ai_limit.resize(s.ai_concurrency as usize);
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = s.clone();
        Ok(s)
    }

    pub fn log(&self, level: &str, topic_id: Option<TopicId>, message: impl Into<String>) {
        write_log(&self.db, &self.sink, log_entry(level, topic_id, message));
        if self.log_count.fetch_add(1, Ordering::Relaxed) % 200 == 199 {
            let _ = self.db.with(|c| logs::trim(c));
        }
    }

    pub fn info(&self, topic_id: Option<TopicId>, message: impl Into<String>) {
        self.log("info", topic_id, message)
    }

    pub fn warn(&self, topic_id: Option<TopicId>, message: impl Into<String>) {
        self.log("warn", topic_id, message)
    }

    pub fn error(&self, topic_id: Option<TopicId>, message: impl Into<String>) {
        self.log("error", topic_id, message)
    }

    /// Logger closure for sources and AI code.
    pub fn log_fn(self: &Arc<Self>, topic_id: Option<TopicId>) -> LogFn {
        let core = Arc::downgrade(self);
        Arc::new(move |msg: String| {
            if let Some(core) = core.upgrade() {
                core.info(topic_id, msg);
            }
        })
    }

    pub fn documents_dir(&self) -> PathBuf {
        self.paths.documents(&self.settings())
    }

    /// `<documents>/<topic name>`.
    pub fn topic_docs_dir(&self, topic: &Topic) -> PathBuf {
        self.documents_dir().join(sanitize(&topic.name, 60))
    }

    pub fn jobs_generation(&self) -> u64 {
        self.jobs_generation.load(Ordering::SeqCst)
    }

    /// Cancels queued AI jobs (requests already in flight finish).
    pub fn cancel_jobs(&self) {
        self.jobs_generation.fetch_add(1, Ordering::SeqCst);
    }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
