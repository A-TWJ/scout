//! Sending items to a Zotero library through the Zotero Web API. The API key is kept in the
//! keychain; the account, target collection and options are in `Settings.zotero`. Each item
//! sent is remembered with the key of the Zotero item it became, so it is not sent twice.

pub mod api;
pub mod map;

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::{anyhow, Result};
use serde_json::Value;

use super::app::{now, Core};
use super::db::{items, zotero};
use super::secrets::ZOTERO_KEY;
use crate::models::{
    Item, ItemFilter, ItemId, Settings, TopicId, ZoteroAccount, ZoteroCollection, ZoteroFailure, ZoteroSendResult,
};
use crate::sources::util::truncate_chars;
use api::{Api, API_BASE, LIMITS, MAX_BATCH};
use map::MapOptions;

const NOT_SET_UP: &str = "Zotero is not set up. Add your Zotero API key in Settings > Integrations.";

async fn stored_key(core: &Arc<Core>) -> Result<Option<String>> {
    let core2 = core.clone();
    let key = tokio::task::spawn_blocking(move || core2.secrets.get(ZOTERO_KEY)).await??;
    Ok(key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty()))
}

fn api<'a>(core: &'a Core, key: &'a str) -> Api<'a> {
    Api { http: &core.http, base: API_BASE, key, limits: &LIMITS }
}

/// Checks and stores a key, recording its account in the settings. An empty key removes
/// the stored one. Returns the saved settings.
pub async fn set_key(core: &Arc<Core>, key: String) -> Result<Settings> {
    let key = key.trim().to_string();
    let mut s = core.settings();
    if key.is_empty() {
        let core2 = core.clone();
        tokio::task::spawn_blocking(move || core2.secrets.delete(ZOTERO_KEY)).await??;
        s.zotero.user_id = 0;
        s.zotero.username.clear();
        return core.save_settings(s);
    }
    let account = api(core, &key).account().await?;
    let core2 = core.clone();
    tokio::task::spawn_blocking(move || core2.secrets.set(ZOTERO_KEY, &key)).await??;
    if s.zotero.user_id != account.user_id {
        // Collections belong to the old account, and so do the items sent there.
        s.zotero.collection_key.clear();
        s.zotero.collection_name.clear();
        let uid = account.user_id;
        core.db.call(move |c| zotero::forget_other_users(c, uid)).await?;
        core.sink.items_changed(None);
    }
    s.zotero.user_id = account.user_id;
    s.zotero.username = account.username;
    core.save_settings(s)
}

/// Asks Zotero which account the stored key belongs to.
pub async fn check(core: &Arc<Core>) -> Result<ZoteroAccount> {
    let key = stored_key(core).await?.ok_or_else(|| anyhow!(NOT_SET_UP))?;
    let account = api(core, &key).account().await?;
    let mut s = core.settings();
    if s.zotero.user_id == account.user_id && s.zotero.username != account.username {
        s.zotero.username = account.username.clone();
        core.save_settings(s)?;
    }
    Ok(account)
}

pub async fn collections(core: &Arc<Core>) -> Result<Vec<ZoteroCollection>> {
    let key = stored_key(core).await?.ok_or_else(|| anyhow!(NOT_SET_UP))?;
    let user_id = core.settings().zotero.user_id;
    if user_id == 0 {
        return Err(anyhow!(NOT_SET_UP));
    }
    api(core, &key).collections(user_id).await
}

/// Sends the starred items of a topic (or of all topics) that are not in Zotero yet.
pub async fn send_starred(core: &Arc<Core>, topic_id: Option<TopicId>) -> Result<ZoteroSendResult> {
    let filter = ItemFilter { topic_id, view: "starred".into(), limit: Some(5000), ..Default::default() };
    let ids: Vec<ItemId> = core.db.call(move |c| items::list(c, &filter)).await?.into_iter().map(|r| r.id).collect();
    if ids.is_empty() {
        return Err(anyhow!("There are no starred items to send."));
    }
    send(core, ids, false).await
}

/// Sends items to Zotero. Items sent before are skipped unless `resend` is set, which
/// creates new Zotero items for them.
pub async fn send(core: &Arc<Core>, ids: Vec<ItemId>, resend: bool) -> Result<ZoteroSendResult> {
    if ids.is_empty() {
        return Err(anyhow!("Select at least one item to send."));
    }
    let settings = core.settings().zotero;
    let key = stored_key(core).await?.filter(|_| settings.user_id != 0).ok_or_else(|| anyhow!(NOT_SET_UP))?;
    let (list, sent_before) = core
        .db
        .call(move |c| {
            let list = items::get_many(c, &ids)?;
            let known = zotero::keys_of(c, &ids)?;
            Ok((list, known))
        })
        .await?;
    let (todo, skipped): (Vec<Item>, Vec<Item>) =
        list.into_iter().partition(|it| resend || !sent_before.contains_key(&it.id));
    let opts = MapOptions {
        include_tags: settings.include_tags,
        collection: Some(settings.collection_key.clone()).filter(|k| !k.is_empty()),
    };
    let out = send_items(&api(core, &key), settings.user_id, &todo, &opts, settings.attach_note).await;

    let created = out.created.clone();
    let uid = settings.user_id;
    let topics = core
        .db
        .call(move |c| {
            let at = now();
            for (id, key) in &created {
                zotero::record(c, *id, uid, key, at)?;
            }
            items::topics_of(c, &created.iter().map(|(id, _)| *id).collect::<Vec<_>>())
        })
        .await?;
    if !out.created.is_empty() {
        match topics.as_slice() {
            [one] => core.sink.items_changed(Some(*one)),
            _ => core.sink.items_changed(None),
        }
    }

    let result = ZoteroSendResult {
        sent: out.created.len() as u32,
        skipped: skipped.len() as u32,
        failed: out.failed,
        notes_failed: out.notes_failed,
    };
    let mut msg = format!("Sent {} item(s) to Zotero", result.sent);
    if result.skipped > 0 {
        msg.push_str(&format!(", {} already there", result.skipped));
    }
    if result.failed.is_empty() && result.notes_failed == 0 {
        core.info(None, msg);
    } else {
        for f in &result.failed {
            msg.push_str(&format!("; \"{}\" failed: {}", f.title, f.message));
        }
        if result.notes_failed > 0 {
            msg.push_str(&format!("; {} summary note(s) could not be added", result.notes_failed));
        }
        core.warn(None, msg);
    }
    Ok(result)
}

/// What one send did, before it is stored.
#[derive(Debug, Default)]
struct Outcome {
    created: Vec<(ItemId, String)>,
    failed: Vec<ZoteroFailure>,
    notes_failed: u32,
}

fn failure(it: &Item, message: String) -> ZoteroFailure {
    ZoteroFailure { item_id: it.id, title: truncate_chars(&it.title, 80), message }
}

/// Creates the items in batches, then their summary notes as children of the new items.
async fn send_items(api: &Api<'_>, user_id: u64, list: &[Item], opts: &MapOptions, attach_note: bool) -> Outcome {
    let mut out = Outcome::default();
    for chunk in list.chunks(MAX_BATCH) {
        let objects: Vec<Value> = chunk.iter().map(|it| map::item_json(it, opts)).collect();
        match api.create(user_id, &objects).await {
            Ok(r) => {
                out.created.extend(r.created.into_iter().map(|(i, key)| (chunk[i].id, key)));
                out.failed.extend(r.failed.into_iter().map(|(i, msg)| failure(&chunk[i], msg)));
            }
            Err(e) => out.failed.extend(chunk.iter().map(|it| failure(it, format!("{e:#}")))),
        }
    }
    if !attach_note {
        return out;
    }
    let by_id: HashMap<ItemId, &Item> = list.iter().map(|it| (it.id, it)).collect();
    let notes: Vec<Value> =
        out.created.iter().filter_map(|(id, key)| by_id.get(id).and_then(|it| map::note_json(it, key))).collect();
    for chunk in notes.chunks(MAX_BATCH) {
        match api.create(user_id, chunk).await {
            Ok(r) => out.notes_failed += r.failed.len() as u32,
            Err(_) => out.notes_failed += chunk.len() as u32,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::api::tests::{ok_json, serve};
    use super::api::Limits;
    use super::*;
    use crate::models::Analysis;
    use serde_json::json;

    fn item(id: ItemId, tldr: &str) -> Item {
        Item {
            id,
            external_id: format!("rss:{id}"),
            source_kind: "rss".into(),
            title: format!("Item {id}"),
            analysis: Some(Analysis { tldr: tldr.into(), ..Default::default() }),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn sends_in_batches_then_attaches_notes() {
        static TEST_LIMITS: Limits = Limits::new();
        // 51 items: a full batch where the first fails, then a batch of one. Item 2 has no
        // summary, so notes go to items 3..=51 (49 notes, one request); one note fails.
        let mut first = serde_json::Map::new();
        for i in 1..MAX_BATCH {
            first.insert(i.to_string(), json!({"key": format!("K{i:07}")}));
        }
        let mut notes = serde_json::Map::new();
        for i in 0..48 {
            notes.insert(i.to_string(), json!({"key": format!("N{i:07}")}));
        }
        let (base, seen) = serve(vec![
            ok_json(&json!({"successful": first, "failed": {"0": {"code": 400, "message": "Bad title"}}}), ""),
            ok_json(&json!({"successful": {"0": {"key": "LAST0001"}}}), ""),
            ok_json(&json!({"successful": notes, "failed": {"48": {"code": 400, "message": "Bad note"}}}), ""),
        ])
        .await;
        let http = reqwest::Client::new();
        let api = Api { http: &http, base: &base, key: "k", limits: &TEST_LIMITS };
        let list: Vec<Item> = (1..=51).map(|i| item(i, if i == 2 { "" } else { "Summary" })).collect();
        let out = send_items(&api, 3, &list, &MapOptions::default(), true).await;

        assert_eq!(
            out.failed,
            vec![ZoteroFailure { item_id: 1, title: "Item 1".into(), message: "Bad title (400)".into() }]
        );
        assert_eq!(out.created.len(), 50);
        assert_eq!(out.created[0], (2, "K0000001".to_string()));
        assert_eq!(out.created.last().unwrap(), &(51, "LAST0001".to_string()));
        assert_eq!(out.notes_failed, 1);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        let body =
            |req: &String| -> Vec<Value> { serde_json::from_str(req.split("\r\n\r\n").nth(1).unwrap()).unwrap() };
        assert_eq!(body(&seen[0]).len(), MAX_BATCH);
        assert_eq!(body(&seen[1]).len(), 1);
        let notes = body(&seen[2]);
        assert_eq!(notes.len(), 49);
        assert_eq!(notes[0]["parentItem"], "K0000002");
        assert_eq!(notes[0]["itemType"], "note");
        assert_eq!(notes[48]["parentItem"], "LAST0001");
    }

    #[tokio::test]
    async fn a_failed_request_fails_its_items() {
        static TEST_LIMITS: Limits = Limits::new();
        let (base, _) = serve(vec![
            "HTTP/1.1 403 Forbidden\r\nContent-Length: 15\r\nConnection: close\r\n\r\nInvalid key 123".to_string(),
        ])
        .await;
        let http = reqwest::Client::new();
        let api = Api { http: &http, base: &base, key: "k", limits: &TEST_LIMITS };
        let out = send_items(&api, 3, &[item(1, "x"), item(2, "y")], &MapOptions::default(), true).await;
        assert!(out.created.is_empty());
        assert_eq!(out.failed.len(), 2);
        assert!(out.failed[0].message.contains("HTTP 403"), "{}", out.failed[0].message);
    }
}
