//! SQLite storage. One connection behind a mutex; async callers go through [`Db::call`],
//! which runs the closure on the blocking thread pool.

pub mod annotations;
pub mod briefings;
pub mod chat;
pub mod config;
pub mod items;
pub mod logs;
pub mod notifyq;
pub mod page_text;
pub mod papers;
mod schema;
pub mod topics;
pub mod usage;
pub mod zotero;

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

pub use schema::latest as schema_version;

use anyhow::{Context, Result};
use rusqlite::Connection;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Db> {
        let conn = Connection::open(path).with_context(|| format!("cannot open the database at {}", path.display()))?;
        Self::init(conn, true)
    }

    pub fn open_in_memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?, false)
    }

    fn init(mut conn: Connection, wal: bool) -> Result<Db> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if wal {
            // journal_mode returns a row, so it cannot go through execute_batch.
            let _: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
        }
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        schema::migrate(&mut conn).context("database migration failed")?;
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves the connection usable; recover it.
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Run on the current thread. Use from sync code or for tiny statements.
    pub fn with<T>(&self, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
        let mut guard = self.lock();
        f(&mut guard)
    }

    /// Run on the blocking pool so async tasks never stall on SQLite.
    pub async fn call<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<T> + Send + 'static,
    {
        let db = self.clone();
        tokio::task::spawn_blocking(move || db.with(f)).await.context("database task failed")?
    }
}
