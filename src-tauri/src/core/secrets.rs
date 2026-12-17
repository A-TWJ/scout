//! Secrets live in the OS keychain (service "app.scout.desktop"). When no keychain is
//! available (e.g. headless Linux without a Secret Service), they fall back to a table in
//! the local database and a warning is logged once.
//!
//! The `secret_index` table records which keys are set, so the UI can show "stored"
//! without touching the keychain. Secret values are never returned to the UI.

use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use super::db::Db;

pub const SERVICE: &str = "app.scout.desktop";

pub fn provider_key(id: &str) -> String {
    format!("provider/{id}/api_key")
}

pub fn source_key(kind: &str) -> String {
    format!("source/{kind}/api_key")
}

/// The Zotero Web API key.
pub const ZOTERO_KEY: &str = "integration/zotero/api_key";

pub fn channel_key(id: &str, field: &str) -> String {
    format!("channel/{id}/{field}")
}

pub fn channel_prefix(id: &str) -> String {
    format!("channel/{id}/")
}

pub struct Secrets {
    db: Db,
    use_keychain: AtomicBool,
    warned: AtomicBool,
    warn: Box<dyn Fn(String) + Send + Sync>,
}

impl Secrets {
    pub fn new(db: Db, warn: Box<dyn Fn(String) + Send + Sync>) -> Self {
        Self { db, use_keychain: AtomicBool::new(true), warned: AtomicBool::new(false), warn }
    }

    /// Database-only store, for tests and environments without a keychain.
    pub fn without_keychain(db: Db) -> Self {
        Self { db, use_keychain: AtomicBool::new(false), warned: AtomicBool::new(true), warn: Box::new(|_| {}) }
    }

    fn fall_back(&self, err: &keyring::Error) {
        self.use_keychain.store(false, Ordering::SeqCst);
        if !self.warned.swap(true, Ordering::SeqCst) {
            (self.warn)(format!(
                "The OS keychain is unavailable ({err}). Secrets are stored in Scout's local database instead."
            ));
        }
    }

    fn entry(&self, key: &str) -> Option<keyring::Entry> {
        if !self.use_keychain.load(Ordering::SeqCst) {
            return None;
        }
        match keyring::Entry::new(SERVICE, key) {
            Ok(e) => Some(e),
            Err(e) => {
                self.fall_back(&e);
                None
            }
        }
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        if let Some(entry) = self.entry(key) {
            match entry.get_password() {
                Ok(v) => return Ok(Some(v)),
                Err(keyring::Error::NoEntry) => {}
                Err(e @ (keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_))) => {
                    self.fall_back(&e)
                }
                Err(e) => return Err(anyhow::anyhow!("cannot read a secret from the keychain: {e}")),
            }
        }
        // Also covers values stored while the keychain was unavailable.
        self.db.with(|c| db_get(c, key))
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        if value.is_empty() {
            return self.delete(key);
        }
        let mut in_keychain = false;
        if let Some(entry) = self.entry(key) {
            match entry.set_password(value) {
                Ok(()) => in_keychain = true,
                Err(e @ (keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_))) => {
                    self.fall_back(&e)
                }
                Err(e) => return Err(anyhow::anyhow!("cannot save the secret in the keychain: {e}")),
            }
        }
        self.db.with(|c| {
            if in_keychain {
                c.execute("DELETE FROM secrets WHERE key = ?1", [key])?;
            } else {
                c.execute(
                    "INSERT INTO secrets (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![key, value],
                )?;
            }
            c.execute("INSERT OR IGNORE INTO secret_index (key) VALUES (?1)", [key])?;
            Ok(())
        })
    }

    pub fn delete(&self, key: &str) -> Result<()> {
        if let Some(entry) = self.entry(key) {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => {}
                Err(e @ (keyring::Error::PlatformFailure(_) | keyring::Error::NoStorageAccess(_))) => {
                    self.fall_back(&e)
                }
                Err(e) => return Err(anyhow::anyhow!("cannot delete the secret from the keychain: {e}")),
            }
        }
        self.db.with(|c| {
            c.execute("DELETE FROM secrets WHERE key = ?1", [key])?;
            c.execute("DELETE FROM secret_index WHERE key = ?1", [key])?;
            Ok(())
        })
    }

    /// Whether a value is recorded for this key (no keychain access).
    pub fn has(&self, key: &str) -> Result<bool> {
        self.db.with(|c| {
            Ok(c.query_row("SELECT 1 FROM secret_index WHERE key = ?1", [key], |_| Ok(())).optional()?.is_some())
        })
    }

    /// Recorded keys starting with `prefix`.
    pub fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>> {
        self.db.with(|c| {
            let mut st = c.prepare("SELECT key FROM secret_index WHERE substr(key, 1, ?2) = ?1 ORDER BY key")?;
            let rows = st
                .query_map(params![prefix, prefix.chars().count() as i64], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<String>>>()?;
            Ok(rows)
        })
    }

    pub fn delete_prefix(&self, prefix: &str) -> Result<()> {
        for key in self.keys_with_prefix(prefix)? {
            self.delete(&key)?;
        }
        Ok(())
    }
}

fn db_get(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM secrets WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_store_round_trip() {
        let s = Secrets::without_keychain(Db::open_in_memory().unwrap());
        s.set(&channel_key("c1", "token"), "abc").unwrap();
        s.set(&channel_key("c1", "password"), "pw").unwrap();
        s.set(&provider_key("p"), "k").unwrap();
        assert_eq!(s.get(&channel_key("c1", "token")).unwrap().as_deref(), Some("abc"));
        assert_eq!(s.keys_with_prefix(&channel_prefix("c1")).unwrap().len(), 2);
        s.set(&channel_key("c1", "token"), "").unwrap();
        assert!(!s.has(&channel_key("c1", "token")).unwrap());
        s.delete_prefix(&channel_prefix("c1")).unwrap();
        assert!(s.keys_with_prefix("channel/").unwrap().is_empty());
        assert!(s.has(&provider_key("p")).unwrap());
    }
}
