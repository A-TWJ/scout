//! Optional API keys for sources (OpenAlex, Semantic Scholar, PubMed, GitHub), stored in
//! the OS keychain and shared by every topic.

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{bail, Result};

use super::app::Core;
use super::secrets::source_key;
use crate::sources;

/// The source kinds that have a key stored.
pub fn stored(core: &Core) -> Vec<String> {
    sources::kinds_with_api_key().into_iter().filter(|k| core.secrets.has(&source_key(k)).unwrap_or(false)).collect()
}

/// Stores `key` for `kind`; an empty key removes the stored one.
pub async fn set(core: &Arc<Core>, kind: &str, key: String) -> Result<()> {
    if !sources::kinds_with_api_key().iter().any(|k| k == kind) {
        bail!("The source \"{kind}\" does not use an API key.");
    }
    let core2 = core.clone();
    let name = source_key(kind);
    tokio::task::spawn_blocking(move || core2.secrets.set(&name, key.trim())).await??;
    Ok(())
}

/// Every stored key, by source kind. A key that cannot be read is skipped with a warning,
/// so the source still runs without it.
pub async fn load(core: &Arc<Core>) -> HashMap<String, String> {
    let core2 = core.clone();
    let read = tokio::task::spawn_blocking(move || {
        let mut keys = HashMap::new();
        let mut errors = vec![];
        for kind in stored(&core2) {
            match core2.secrets.get(&source_key(&kind)) {
                Ok(Some(k)) if !k.trim().is_empty() => {
                    keys.insert(kind, k);
                }
                Ok(_) => {}
                Err(e) => errors.push(format!("cannot read the {kind} API key: {e:#}")),
            }
        }
        (keys, errors)
    })
    .await;
    match read {
        Ok((keys, errors)) => {
            for e in errors {
                core.warn(None, e);
            }
            keys
        }
        Err(e) => {
            core.warn(None, format!("cannot read source API keys: {e}"));
            HashMap::new()
        }
    }
}
