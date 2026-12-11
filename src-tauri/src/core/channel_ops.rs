//! Notification channel operations. Secret fields go to the keychain, never to the DB.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde_json::Value;

use super::app::Core;
use super::db::{config, topics};
use super::secrets::{channel_key, channel_prefix};
use crate::models::Channel;
use crate::notify;

const META_SEEDED: &str = "channels_seeded";

fn secret_fields(kind: &str) -> Vec<String> {
    notify::registry()
        .into_iter()
        .filter(|i| i.kind == kind)
        .flat_map(|i| i.fields.into_iter().filter(|f| f.secret).map(|f| f.key))
        .collect()
}

fn with_stored(core: &Core, mut ch: Channel) -> Channel {
    let prefix = channel_prefix(&ch.id);
    ch.stored_secrets = core
        .secrets
        .keys_with_prefix(&prefix)
        .unwrap_or_default()
        .into_iter()
        .map(|k| k[prefix.len()..].to_string())
        .collect();
    ch
}

pub async fn list(core: &Arc<Core>) -> Result<Vec<Channel>> {
    let list = core.db.call(|c| config::list_channels(c)).await?;
    Ok(list.into_iter().map(|ch| with_stored(core, ch)).collect())
}

/// `secrets`: only the keys present change; "" deletes a stored secret.
pub async fn save(core: &Arc<Core>, mut ch: Channel, secrets: HashMap<String, String>) -> Result<Channel> {
    let kinds = notify::registry();
    let info = kinds.iter().find(|i| i.kind == ch.kind);
    if info.is_none() && !kinds.is_empty() {
        return Err(anyhow!("Unknown channel type \"{}\".", ch.kind));
    }
    if ch.id.trim().is_empty() {
        ch.id = uuid::Uuid::new_v4().to_string();
    }
    ch.name = ch.name.trim().to_string();
    if ch.name.is_empty() {
        ch.name = info.map(|i| i.name.clone()).unwrap_or_else(|| ch.kind.clone());
    }
    let secret_keys = secret_fields(&ch.kind);
    let mut secrets = secrets;
    match &mut ch.params {
        Value::Object(map) => {
            // A secret typed into params is moved to the keychain.
            for k in &secret_keys {
                if let Some(v) = map.remove(k) {
                    if let Some(s) = v.as_str().filter(|s| !s.is_empty()) {
                        secrets.entry(k.clone()).or_insert_with(|| s.to_string());
                    }
                }
            }
        }
        _ => ch.params = Value::Object(Default::default()),
    }
    let to_save = ch.clone();
    core.db.call(move |c| config::save_channel(c, &to_save)).await?;
    let core2 = core.clone();
    let id = ch.id.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        for (k, v) in secrets {
            if k.is_empty() || k.contains('/') {
                continue;
            }
            core2.secrets.set(&channel_key(&id, &k), v.trim())?;
        }
        Ok(())
    })
    .await??;
    Ok(with_stored(core, ch))
}

pub async fn delete(core: &Arc<Core>, id: &str) -> Result<()> {
    let id_owned = id.to_string();
    core.db
        .call(move |c| {
            config::delete_channel(c, &id_owned)?;
            for mut t in topics::list(c)? {
                if t.notify.channel_ids.iter().any(|x| x == &id_owned) {
                    t.notify.channel_ids.retain(|x| x != &id_owned);
                    topics::update(c, &t)?;
                }
            }
            Ok(())
        })
        .await?;
    let core2 = core.clone();
    let prefix = channel_prefix(id);
    tokio::task::spawn_blocking(move || core2.secrets.delete_prefix(&prefix)).await??;
    Ok(())
}

/// First run: add a "Desktop" channel when the build has one.
pub fn seed_defaults(core: &Core) -> Result<()> {
    if core.db.with(|c| config::get_meta(c, META_SEEDED))?.is_some() {
        return Ok(());
    }
    let Some(info) = notify::registry().into_iter().find(|i| i.kind == "desktop") else {
        return Ok(());
    };
    let ch = Channel {
        id: "desktop".into(),
        kind: info.kind,
        name: if info.name.is_empty() { "Desktop".into() } else { info.name },
        enabled: true,
        params: serde_json::json!({}),
        stored_secrets: vec![],
    };
    core.db.with(|c| {
        if config::list_channels(c)?.is_empty() {
            config::save_channel(c, &ch)?;
        }
        config::set_meta(c, META_SEEDED, "1")
    })
}
