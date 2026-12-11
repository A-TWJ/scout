//! Providers, channels, settings and small key/value metadata.

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::models::{Channel, ProviderConfig, Settings};

fn list_json<T: serde::de::DeserializeOwned>(c: &Connection, table: &str) -> Result<Vec<T>> {
    let mut st = c.prepare(&format!("SELECT json FROM {table} ORDER BY position, rowid"))?;
    let rows = st.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.iter().filter_map(|j| serde_json::from_str(j).ok()).collect())
}

fn upsert_json(c: &Connection, table: &str, id: &str, json: String) -> Result<()> {
    let next: i64 = c.query_row(&format!("SELECT COALESCE(MAX(position), 0) + 1 FROM {table}"), [], |r| r.get(0))?;
    c.execute(
        &format!(
            "INSERT INTO {table} (id, json, position) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json"
        ),
        params![id, json, next],
    )?;
    Ok(())
}

// ---- providers

pub fn list_providers(c: &Connection) -> Result<Vec<ProviderConfig>> {
    list_json(c, "providers")
}

pub fn get_provider(c: &Connection, id: &str) -> Result<Option<ProviderConfig>> {
    Ok(list_providers(c)?.into_iter().find(|p| p.id == id))
}

pub fn save_provider(c: &Connection, p: &ProviderConfig) -> Result<()> {
    let mut stored = p.clone();
    stored.has_key = false;
    upsert_json(c, "providers", &p.id, serde_json::to_string(&stored)?)
}

pub fn delete_provider(c: &Connection, id: &str) -> Result<()> {
    c.execute("DELETE FROM providers WHERE id = ?1", [id])?;
    Ok(())
}

// ---- channels

pub fn list_channels(c: &Connection) -> Result<Vec<Channel>> {
    list_json(c, "channels")
}

pub fn get_channel(c: &Connection, id: &str) -> Result<Option<Channel>> {
    Ok(list_channels(c)?.into_iter().find(|ch| ch.id == id))
}

pub fn save_channel(c: &Connection, ch: &Channel) -> Result<()> {
    let mut stored = ch.clone();
    stored.stored_secrets.clear();
    upsert_json(c, "channels", &ch.id, serde_json::to_string(&stored)?)
}

pub fn delete_channel(c: &Connection, id: &str) -> Result<()> {
    c.execute("DELETE FROM channels WHERE id = ?1", [id])?;
    c.execute("DELETE FROM notify_queue WHERE channel_id = ?1", [id])?;
    c.execute("DELETE FROM notified_items WHERE channel_id = ?1", [id])?;
    Ok(())
}

// ---- settings

pub fn load_settings(c: &Connection) -> Result<Settings> {
    let json: Option<String> = c.query_row("SELECT json FROM settings WHERE id = 1", [], |r| r.get(0)).optional()?;
    Ok(json.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default())
}

pub fn save_settings(c: &Connection, s: &Settings) -> Result<()> {
    c.execute(
        "INSERT INTO settings (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = excluded.json",
        [serde_json::to_string(s)?],
    )?;
    Ok(())
}

// ---- meta

pub fn get_meta(c: &Connection, key: &str) -> Result<Option<String>> {
    Ok(c.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
}

pub fn set_meta(c: &Connection, key: &str, value: &str) -> Result<()> {
    c.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}
