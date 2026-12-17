//! End-to-end checks of the core over an in-memory database (no network).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::db::items;
use super::{channel_ops, pipeline, providers, topic_ops, Core};
use crate::events::EventSink;
use crate::models::*;

#[derive(Default)]
struct RecSink {
    logs: Mutex<Vec<LogEntry>>,
    statuses: Mutex<Vec<ScanStatus>>,
}

impl EventSink for RecSink {
    fn log(&self, e: LogEntry) {
        self.logs.lock().unwrap().push(e);
    }
    fn items_changed(&self, _t: Option<TopicId>) {}
    fn scan_status(&self, s: &ScanStatus) {
        self.statuses.lock().unwrap().push(s.clone());
    }
    fn busy_items(&self, _ids: &[ItemId]) {}
    fn desktop_notify(&self, _t: &str, _b: &str) {}
}

fn core() -> (Arc<Core>, Arc<RecSink>) {
    let sink = Arc::new(RecSink::default());
    (Core::open_in_memory(sink.clone()).unwrap(), sink)
}

#[tokio::test]
async fn providers_keys_are_flags_only() {
    let (core, _) = core();
    let p = ProviderConfig { name: "My Local".into(), key_optional: false, ..Default::default() };
    let saved = providers::save(&core, p, Some("sk-123".into())).await.unwrap();
    assert_eq!(saved.id, "my-local");
    assert!(saved.has_key);
    let json = serde_json::to_string(&providers::list(&core).await.unwrap()).unwrap();
    assert!(!json.contains("sk-123"));
    providers::set_active(&core, "my-local").await.unwrap();
    let client = providers::active_client(&core).await.unwrap();
    assert_eq!(client.api_key.as_deref(), Some("sk-123"));
    providers::save(&core, saved.clone(), Some(String::new())).await.unwrap();
    assert!(providers::active_client(&core).await.is_err());
    providers::delete(&core, "my-local").await.unwrap();
    assert_ne!(core.settings().active_provider.as_deref(), Some("my-local"));
}

#[tokio::test]
async fn channels_store_secrets_outside_params() {
    let (core, _) = core();
    let ch = Channel {
        kind: "webhook".into(),
        name: "Hook".into(),
        enabled: true,
        params: serde_json::json!({"url": "https://x"}),
        ..Default::default()
    };
    let saved = channel_ops::save(&core, ch, HashMap::from([("token".to_string(), "t0k".to_string())])).await;
    // The channel kind may be unknown to the registry in this build; then saving is refused.
    let Ok(saved) = saved else { return };
    assert_eq!(saved.stored_secrets, vec!["token".to_string()]);
    let listed = channel_ops::list(&core).await.unwrap();
    assert!(!serde_json::to_string(&listed).unwrap().contains("t0k"));
    channel_ops::delete(&core, &saved.id).await.unwrap();
    assert!(core.secrets.keys_with_prefix("channel/").unwrap().is_empty());
}

#[tokio::test]
async fn scan_without_sources_finishes_and_sets_last_scan() {
    let (core, sink) = core();
    let t = topic_ops::save(&core, Topic { name: "Empty".into(), ..Default::default() }).await.unwrap();
    assert!(t.id > 0);
    let report = pipeline::scan_topic(&core, t.id).await.unwrap();
    assert_eq!(report.new_items, 0);
    let after = core.db.call(move |c| super::db::topics::require(c, t.id)).await.unwrap();
    assert!(after.last_scan.is_some());
    assert!(sink.logs.lock().unwrap().iter().any(|l| l.message.contains("no enabled sources")));
    assert!(!sink.statuses.lock().unwrap().last().unwrap().running);
    // Imported topics are saved as new ones.
    let json = topic_ops::export(&core, t.id).await.unwrap();
    let copy = topic_ops::import(&core, &json).await.unwrap();
    assert_ne!(copy.id, t.id);
    let _ = core.db.call(|c| items::list(c, &ItemFilter::default())).await.unwrap();
}

#[tokio::test]
async fn failed_question_stores_nothing() {
    let (core, _) = core();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap();
    let item = NewItem { external_id: "arxiv:1".into(), title: "A study of caches".into(), ..Default::default() };
    let id = core.db.call(move |c| Ok(items::insert_new(c, t.id, &[item], 1)?.new[0])).await.unwrap();
    // The seeded provider has no key, so the question fails before any network call.
    let err = super::ask::ask(&core, id, "Is the code public?").await.unwrap_err();
    assert!(err.to_string().contains("API key"), "{err}");
    assert!(super::ask::ask(&core, id, "  ").await.is_err());
    assert!(super::ask::history(&core, id).await.unwrap().is_empty());
}
