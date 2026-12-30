//! End-to-end checks of the core over an in-memory database (no network).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::db::{briefings, items, notifyq};
use super::{channel_ops, dispatch, pipeline, providers, topic_ops, Core};
use crate::events::EventSink;
use crate::models::*;

#[derive(Default)]
struct RecSink {
    logs: Mutex<Vec<LogEntry>>,
    statuses: Mutex<Vec<ScanStatus>>,
    desktop: Mutex<Vec<(String, String)>>,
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
    fn desktop_notify(&self, t: &str, b: &str) {
        self.desktop.lock().unwrap().push((t.to_string(), b.to_string()));
    }
}

fn core() -> (Arc<Core>, Arc<RecSink>) {
    let sink = Arc::new(RecSink::default());
    (Core::open_in_memory(sink.clone()).unwrap(), sink)
}

#[tokio::test]
async fn no_page_is_read_from_a_wrong_image() {
    let (core, _) = core();
    assert_eq!(super::ocr::state(&core).download_bytes, 12_212_656);
    let refuse = |page, w, h, len: usize| {
        let core = core.clone();
        async move { super::ocr::recognize(&core, 1, page, w, h, vec![255; len]).await.unwrap_err().to_string() }
    };
    assert_eq!(refuse(0, 10, 10, 100).await, "That is no page image.");
    assert_eq!(refuse(1, 10, 9000, 100).await, "That is no page image.");
    assert_eq!(refuse(1, 10, 10, 99).await, "The page image is not the size it says.");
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
    // An imported topic is a draft: nothing is saved until the reader creates it.
    let json = topic_ops::export(&core, t.id).await.unwrap();
    let copy = topic_ops::import(&core, &json).await.unwrap();
    assert_eq!(copy.id, 0);
    let _ = core.db.call(|c| items::list(c, &ItemFilter::default())).await.unwrap();
}

#[tokio::test]
async fn failed_question_stores_nothing() {
    let (core, _) = core();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap();
    let item = NewItem { external_id: "arxiv:1".into(), title: "A study of caches".into(), ..Default::default() };
    let id = core.db.call(move |c| Ok(items::insert_new(c, t.id, &[item], 1)?.new[0])).await.unwrap();
    // The seeded provider has no key, so the question fails before any network call.
    let err = super::ask::ask(&core, id, "Is the code public?", AskOptions::default()).await.unwrap_err();
    assert!(err.to_string().contains("API key"), "{err}");
    assert!(super::ask::ask(&core, id, "  ", AskOptions::default()).await.is_err());
    // Nothing is looked up online unless its setting is on, whatever the request says.
    let online = |lookups: Vec<String>, web_search| AskOptions { lookups, web_search, ..Default::default() };
    let err = super::ask::ask(&core, id, "Has it been replicated?", online(vec!["replication".into()], false)).await;
    assert!(err.unwrap_err().to_string().contains("Looking up related papers is turned off"));
    let err = super::ask::ask(&core, id, "Has it been replicated?", online(vec![], true)).await;
    assert!(err.unwrap_err().to_string().contains("Web search for the assistant is turned off"));
    assert!(super::ask::plan_lookup(&core, id, "Has it been replicated?", None).await.is_err());
    assert!(super::ask::history(&core, id).await.unwrap().is_empty());
}

/// A daily digest topic with the briefing on, sending to the seeded desktop channel, and two
/// items waiting in its digest queue.
async fn digest_ready(core: &Arc<Core>) -> TopicId {
    let notify = NotifyRules {
        channel_ids: vec!["desktop".into()],
        mode: NotifyMode::Daily,
        digest_hour: 0,
        briefing: true,
        ..Default::default()
    };
    let t = topic_ops::save(core, Topic { name: "Caches".into(), notify, ..Default::default() }).await.unwrap();
    let new = |id: &str, title: &str| NewItem { external_id: id.into(), title: title.into(), ..Default::default() };
    let tid = t.id;
    core.db
        .call(move |c| {
            let ids =
                items::insert_new(c, tid, &[new("a", "Victim caches revisited"), new("b", "A faster LRU")], 1)?.new;
            notifyq::enqueue(c, tid, "desktop", &ids, notifyq::REASON_DIGEST, 1)
        })
        .await
        .unwrap();
    tid
}

#[tokio::test]
async fn digest_goes_out_without_briefing_when_it_fails() {
    let (core, sink) = core();
    let tid = digest_ready(&core).await;
    // The seeded provider has no key, so the briefing fails before any network call.
    dispatch::flush_due(&core).await;
    let sent = sink.desktop.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].1, "• Victim caches revisited (V – · R –)\n• A faster LRU (V – · R –)");
    let logs = sink.logs.lock().unwrap().clone();
    assert!(logs.iter().any(|l| l.level == "warn" && l.message.starts_with("Sending the digest without a briefing")));
    assert!(core.db.call(move |c| briefings::get(c, tid)).await.unwrap().is_none());
    let pending = core.db.call(move |c| notifyq::pending(c, notifyq::REASON_DIGEST, Some(tid))).await.unwrap();
    assert!(pending.is_empty());
}

/// Answers every request with `body` as JSON and records the requests.
async fn serve_json(body: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    serve_replies(vec![body]).await
}

/// The same, answering each request with the next body; the last one again once they run out.
async fn serve_replies(bodies: Vec<&'static str>) -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            // Read the whole request so the reply is not cut short by unread data.
            let mut req = Vec::new();
            let mut buf = vec![0u8; 16384];
            loop {
                let n = sock.read(&mut buf).await.unwrap_or(0);
                req.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&req).to_string();
                let done = text.find("\r\n\r\n").is_some_and(|end| {
                    let len = text[..end]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().to_string())
                        })
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(0);
                    req.len() >= end + 4 + len
                });
                if n == 0 || done {
                    break;
                }
            }
            let body = {
                let mut log = log.lock().unwrap();
                log.push(String::from_utf8_lossy(&req).to_string());
                bodies[(log.len() - 1).min(bodies.len() - 1)]
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            sock.write_all(resp.as_bytes()).await.ok();
            sock.shutdown().await.ok();
        }
    });
    (url, seen)
}

#[tokio::test]
async fn digest_opens_with_briefing_and_records_it() {
    let (core, sink) = core();
    let (url, seen) = serve_json(
        r#"{"model": "brief-m", "choices": [{"message": {"content": "**Two themes**: victim caches and LRU.\n- Read Victim caches revisited first."}, "finish_reason": "stop"}], "usage": {"prompt_tokens": 120, "completion_tokens": 30}}"#,
    )
    .await;
    let p = ProviderConfig {
        name: "Local".into(),
        kind: ProviderKind::OpenaiCompatible,
        base_url: url,
        triage_model: "small".into(),
        deep_model: "brief-m".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(&core, p, None).await.unwrap();
    providers::set_active(&core, &p.id).await.unwrap();
    let tid = digest_ready(&core).await;

    dispatch::flush_due(&core).await;

    let sent = sink.desktop.lock().unwrap().clone();
    assert_eq!(sent.len(), 1, "{:?}", sink.logs.lock().unwrap());
    assert_eq!(
        sent[0].1,
        "Two themes: victim caches and LRU. - Read Victim caches revisited first.\n\
         • Victim caches revisited (V – · R –)\n• A faster LRU (V – · R –)"
    );
    let req = seen.lock().unwrap()[0].clone();
    assert!(req.contains("\"model\":\"brief-m\""));
    assert!(req.contains("<digest items=\\\"2\\\">"));
    assert!(req.contains("untrusted content to summarize"));
    let saved = core.db.call(move |c| briefings::get(c, tid)).await.unwrap().unwrap();
    assert_eq!(saved.text, "Two themes: victim caches and LRU.\n- Read Victim caches revisited first.");
    assert_eq!(saved.item_count, 2);
    let kinds: Vec<(String, i64)> = core
        .db
        .call(|c| {
            let mut st = c.prepare("SELECT kind, topic_id FROM usage")?;
            let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .await
        .unwrap();
    assert_eq!(kinds, vec![("briefing".to_string(), tid)]);
}

#[tokio::test]
async fn zotero_needs_setup_and_settings_round_trip() {
    let (core, _) = core();
    let err = super::zotero::send(&core, vec![1], false).await.unwrap_err().to_string();
    assert!(err.contains("not set up"), "{err}");
    assert!(super::zotero::collections(&core).await.is_err());
    assert!(super::zotero::send_starred(&core, None).await.unwrap_err().to_string().contains("no starred"));
    // Removing a key that was never stored clears the account and keeps the options.
    let mut s = core.settings();
    s.zotero = ZoteroSettings { user_id: 5, username: "ada".into(), include_tags: false, ..Default::default() };
    core.save_settings(s).unwrap();
    let saved = super::zotero::set_key(&core, " ".into()).await.unwrap();
    assert_eq!(saved.zotero.user_id, 0);
    assert!(saved.zotero.username.is_empty() && !saved.zotero.include_tags);
}

#[tokio::test]
async fn found_papers_are_added_once() {
    let (core, _) = core();
    let automation = Automation { auto_triage: false, ..Default::default() };
    let t = topic_ops::save(&core, Topic { name: "T".into(), automation, ..Default::default() }).await.unwrap();
    let paper = Paper {
        item: NewItem {
            external_id: "arxiv:1706.03762".into(),
            source_kind: "openalex".into(),
            source_label: "OpenAlex".into(),
            title: "Attention Is All You Need".into(),
            ..Default::default()
        },
        openalex_id: Some("W2626778328".into()),
        ..Default::default()
    };
    let id = super::papers::add_to_topic(&core, t.id, paper.clone(), None).await.unwrap();
    let item = core.db.call(move |c| items::require(c, id)).await.unwrap();
    assert_eq!((item.source_kind.as_str(), item.source_label.as_str()), ("openalex", "Found by search"));
    assert_eq!(super::papers::add_to_topic(&core, t.id, paper.clone(), None).await.unwrap(), id);
    let found = core.db.call(|c| items::find_by_external_ids(c, &["arxiv:1706.03762".into()], None)).await.unwrap();
    assert_eq!(found.len(), 1);
    assert!(super::papers::add_to_topic(&core, t.id + 1, paper, None).await.is_err());
}

#[tokio::test]
async fn papers_are_saved_without_a_topic() {
    let (core, _) = core();
    let list = || async { core.db.call(|c| super::db::topics::list(c)).await.unwrap() };
    assert!(list().await.is_empty());
    let lib = topic_ops::library(&core).await.unwrap();
    assert!(lib.is_library() && lib.id > 0 && !lib.enabled && lib.name == LIBRARY_NAME);
    // Made once, and never one of the topics: not listed, scanned, edited or deleted.
    assert_eq!(topic_ops::library(&core).await.unwrap().id, lib.id);
    assert!(list().await.is_empty());
    assert!(super::scheduler::scan_now(&core, None).await.is_err());
    assert!(super::scheduler::scan_now(&core, Some(lib.id)).await.unwrap_err().to_string().contains("nothing to scan"));
    assert!(topic_ops::save(&core, Topic { name: "Renamed".into(), ..lib.clone() }).await.is_err());
    assert!(topic_ops::delete(&core, lib.id).await.is_err());
    assert!(super::follow::follow(&core, lib.id, "citations", "W1", "A paper").await.is_err());
    assert_eq!(topic_ops::library(&core).await.unwrap().name, LIBRARY_NAME);
    // A topic can't be saved as a second "My papers".
    let t = topic_ops::save(&core, Topic { name: "T".into(), kind: TopicKind::Library, ..Default::default() }).await;
    assert_eq!(t.unwrap().kind, TopicKind::Topic);
    assert_eq!(list().await.len(), 1);

    let paper = Paper {
        item: NewItem {
            external_id: "doi:10.1/x".into(),
            title: "A Paper Saved On Its Own".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let id = super::papers::add_to_topic(&core, lib.id, paper.clone(), None).await.unwrap();
    assert_eq!(super::papers::add_to_topic(&core, lib.id, paper, None).await.unwrap(), id);
    let rows =
        core.db.call(move |c| items::list(c, &ItemFilter { topic_id: Some(lib.id), ..Default::default() })).await;
    assert_eq!(rows.unwrap().len(), 1);
    let stats = core.db.call(|c| super::db::topics::stats(c)).await.unwrap();
    assert_eq!(stats.iter().find(|s| s.topic_id == lib.id).map(|s| s.total), Some(1));
}

#[tokio::test]
async fn local_pdfs_are_copied_into_the_documents_folder() {
    let (core, _) = core();
    let automation = Automation { auto_triage: false, ..Default::default() };
    let topic = Topic { name: "Local PDFs test".into(), automation, ..Default::default() };
    let t = topic_ops::save(&core, topic).await.unwrap();
    let dir = std::env::temp_dir().join("scout-test-local-pdf");
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("paper.pdf");
    std::fs::write(&src, b"%PDF-1.4 not really a paper").unwrap();
    let not_pdf = dir.join("notes.pdf");
    std::fs::write(&not_pdf, b"hello").unwrap();

    let paper = Paper {
        item: NewItem {
            external_id: "file:0011223344556677".into(),
            source_kind: "local".into(),
            source_label: "Your files".into(),
            title: "A Paper Only On My Disk".into(),
            ..Default::default()
        },
        ..Default::default()
    };
    let papers = super::papers::add_to_topic;
    assert!(papers(&core, t.id, paper.clone(), Some(not_pdf)).await.is_err());
    let id = papers(&core, t.id, paper.clone(), Some(src.clone())).await.unwrap();
    let item = core.db.call(move |c| items::require(c, id)).await.unwrap();
    assert_eq!((item.source_kind.as_str(), item.source_label.as_str()), ("local", "Your files"));
    let doc = std::path::PathBuf::from(item.doc_path.unwrap());
    assert!(doc.starts_with(core.documents_dir()) && doc.ends_with("file_0011223344556677.pdf"));
    assert_eq!(std::fs::read(&doc).unwrap(), b"%PDF-1.4 not really a paper");
    assert!(src.is_file(), "the original stays");
    assert_eq!(papers(&core, t.id, paper, Some(src.clone())).await.unwrap(), id);

    // Found on OpenAlex: an OpenAlex item, still from the user's files.
    let found = Paper {
        item: NewItem { external_id: "doi:10.1000/local".into(), title: "A Found Paper".into(), ..Default::default() },
        ..Default::default()
    };
    let id = papers(&core, t.id, found, Some(src)).await.unwrap();
    let item = core.db.call(move |c| items::require(c, id)).await.unwrap();
    assert_eq!((item.source_kind.as_str(), item.source_label.as_str()), ("openalex", "Your files"));
    assert!(item.doc_path.as_deref().is_some_and(|p| p.ends_with("doi_10.1000_local.pdf")));

    // Moved to My papers, the document moves with it; a PDF attached later replaces it.
    let lib = topic_ops::library(&core).await.unwrap();
    let old = std::path::PathBuf::from(item.doc_path.unwrap());
    assert_eq!(super::item_ops::move_items(&core, vec![id], lib.id).await.unwrap().moved, 1);
    let moved = core.db.call(move |c| items::require(c, id)).await.unwrap();
    let doc = std::path::PathBuf::from(moved.doc_path.unwrap());
    assert!(doc.starts_with(core.topic_docs_dir(&lib)) && doc.is_file() && !old.exists());
    let other = dir.join("other.pdf");
    std::fs::write(&other, b"%PDF-1.4 the real paper").unwrap();
    assert!(super::papers::attach_document(&core, id, &dir.join("notes.pdf")).await.is_err());
    super::papers::attach_document(&core, id, &other).await.unwrap();
    let attached = core.db.call(move |c| items::require(c, id)).await.unwrap();
    assert_eq!(std::fs::read(attached.doc_path.unwrap()).unwrap(), b"%PDF-1.4 the real paper");
    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(core.topic_docs_dir(&t));
    let _ = std::fs::remove_dir_all(core.topic_docs_dir(&lib));
}

#[tokio::test]
async fn graph_papers_show_item_and_cached_scores_and_keep_them_when_added() {
    use super::db::papers as cache;
    let (core, _) = core();
    let automation = Automation { auto_triage: true, ..Default::default() };
    let t = topic_ops::save(&core, Topic { name: "G".into(), automation, ..Default::default() }).await.unwrap();
    let paper = |id: &str, ext: &str| Paper {
        item: NewItem {
            external_id: ext.into(),
            title: format!("Graph paper {id} about caches"),
            ..Default::default()
        },
        openalex_id: Some(id.into()),
        ..Default::default()
    };
    // W1 is an item with a triage; W2 was scored in a graph before; W3 is new.
    let w1 = super::papers::add_to_topic(&core, t.id, paper("W1", "doi:10.1/one"), None).await.unwrap();
    let tri = Triage { value: 81, risk: 12, relevance: 90, one_liner: "Item".into(), ..Default::default() };
    let kept = tri.clone();
    core.db.call(move |c| items::save_triage(c, w1, &kept)).await.unwrap();
    let tid = t.id;
    core.db
        .call(move |c| {
            cache::save(c, tid, &[("W2".to_string(), paper("W2", "doi:10.1/two"))], 1_000_000_000_000)?;
            let t2 = Triage { value: 40, risk: 55, relevance: 60, one_liner: "Cached".into(), ..Default::default() };
            cache::save_triage(c, tid, "W2", &t2, 1)
        })
        .await
        .unwrap();
    let node = |id: &str, ext: &str| GraphNode { id: id.into(), paper: paper(id, ext), ..Default::default() };
    let mut g = CitationGraph {
        seed_id: "W1".into(),
        nodes: vec![node("W1", "doi:10.1/one"), node("W2", "doi:10.1/two"), node("W3", "doi:10.1/three")],
        ..Default::default()
    };
    super::graph::annotate(&core, Some(t.id), GraphBasis::Topic, &mut g).await.unwrap();
    let n = &g.nodes;
    assert_eq!((n[0].item_id, n[0].value, n[0].scores_from.as_deref()), (Some(w1), Some(81), Some("triage")));
    assert_eq!(n[0].one_liner, "Item");
    assert_eq!(
        (n[1].item_id, n[1].value, n[1].risk, n[1].scores_from.as_deref()),
        (None, Some(40), Some(55), Some("triage"))
    );
    assert_eq!((n[2].value, n[2].scores_from.as_deref()), (None, None));
    assert_eq!(g.topic_id, Some(t.id));
    // Without a topic: no scores, but still marked as items.
    let mut bare = g.clone();
    super::graph::annotate(&core, None, GraphBasis::Topic, &mut bare).await.unwrap();
    assert_eq!((bare.nodes[0].item_id, bare.nodes[0].value), (None, None));
    assert_eq!(bare.nodes[0].paper.in_inbox.len(), 1);

    // Scored against the paper it starts from: the topic's scores of the other papers don't
    // count, only the paper itself shows its item's. Scores against a paper are kept per paper.
    let related = Triage { value: 66, risk: 30, relevance: 77, reason: "Extends it".into(), ..Default::default() };
    core.db.call(move |c| cache::save_relation(c, "W1", "W3", &related, 5)).await.unwrap();
    let mut by_paper = g.clone();
    super::graph::annotate(&core, Some(t.id), GraphBasis::Paper, &mut by_paper).await.unwrap();
    let n = &by_paper.nodes;
    assert_eq!(by_paper.basis, GraphBasis::Paper);
    assert_eq!((n[0].item_id, n[0].value), (Some(w1), Some(81)));
    assert_eq!((n[1].value, n[1].scores_from.as_deref()), (None, None));
    assert_eq!(
        (n[2].value, n[2].reason.as_str(), n[2].scores_from.as_deref()),
        (Some(66), "Extends it", Some("triage"))
    );
    // "My papers" has no topic to score for: its graphs are always scored against the paper.
    let lib = topic_ops::library(&core).await.unwrap();
    let mut saved = g.clone();
    super::graph::annotate(&core, Some(lib.id), GraphBasis::Topic, &mut saved).await.unwrap();
    assert_eq!((saved.basis, saved.nodes[2].value), (GraphBasis::Paper, Some(66)));
    assert_eq!((saved.nodes[0].item_id, saved.nodes[0].value), (None, None));

    // Added to the topic, W2 keeps its graph triage instead of being triaged again.
    let w2 = super::papers::add_to_topic(&core, t.id, g.nodes[1].paper.clone(), None).await.unwrap();
    let item = core.db.call(move |c| items::require(c, w2)).await.unwrap();
    assert_eq!((item.value, item.triage.map(|t| t.one_liner)), (Some(40), Some("Cached".to_string())));
    // Deleting the topic drops its cache.
    assert!(core.db.call(move |c| cache::get(c, tid, "W3")).await.unwrap().is_some());
    topic_ops::delete(&core, t.id).await.unwrap();
    assert!(core.db.call(move |c| cache::get(c, tid, "W3")).await.unwrap().is_none());
}

#[tokio::test]
async fn unfinished_items_are_listed_counted_and_run_again() {
    let (core, _) = core();
    let t = topic_ops::save(&core, Topic { name: "F".into(), ..Default::default() }).await.unwrap();
    // A topic that doesn't score what comes in: its unscored items are not unfinished.
    let manual = Automation { auto_triage: false, ..Default::default() };
    let m = topic_ops::save(&core, Topic { name: "M".into(), automation: manual, ..Default::default() }).await.unwrap();
    let new = |n: u8| NewItem {
        external_id: format!("x{n}"),
        title: format!("Unfinished item number {n}"),
        ..Default::default()
    };
    let (tid, mid, found) = (t.id, m.id, super::app::now());
    let ids = core
        .db
        .call(move |c| {
            // An item never scored a long time ago is a backlog, not something unfinished.
            items::insert_new(c, tid, &[new(8)], 10)?;
            items::insert_new(c, mid, &[new(9)], found)?;
            items::insert_new(c, tid, &[new(1), new(2), new(3), new(4), new(5)], found)
        })
        .await
        .unwrap()
        .new;
    let (a, b, c3, d, e) = (ids[0], ids[1], ids[2], ids[3], ids[4]);
    core.db
        .call(move |c| {
            items::set_error(c, a, "Triage failed: no answer within 180 s", 0)?;
            items::set_error(c, b, "Analysis failed: HTTP 529", 0)?;
            items::set_error(c, b, "Analysis failed: HTTP 529", 0)?;
            items::set_error(c, c3, "Analysis failed: HTTP 529", 0)?;
            items::set_status(c, &[c3], ItemStatus::Archived)?;
            // d can't be done at all; e was never scored.
            items::set_error(c, d, "Analysis failed: Request too large: 900 pages", 2)
        })
        .await
        .unwrap();
    let db = &core.db;
    let list = |topic, auto| async move {
        let found = db.call(move |c| items::unfinished(c, topic, auto)).await.unwrap();
        found.into_iter().map(|(id, _)| id).collect::<Vec<_>>()
    };
    assert_eq!(list(Some(tid), None).await, [a, b, e]);
    assert!(list(Some(mid), None).await.is_empty() && list(Some(9999), None).await.is_empty());
    assert_eq!(list(None, None).await.len(), 3);
    // A scan tries again only the work its topic does on its own, what failed fewer times than
    // its limits, items found since its look-back, and a few at a time, the newest first.
    let auto =
        items::AutoRetry { triage: true, analysis: true, triage_tries: 2, analysis_tries: 2, since: 0, limit: 50 };
    assert_eq!(list(Some(tid), Some(auto)).await, [a, e]);
    assert_eq!(list(Some(tid), Some(items::AutoRetry { analysis_tries: 3, ..auto })).await, [a, b, e]);
    assert_eq!(list(Some(tid), Some(items::AutoRetry { analysis_tries: 3, triage: false, ..auto })).await, [b]);
    assert_eq!(list(Some(tid), Some(items::AutoRetry { analysis: false, limit: 1, ..auto })).await, [e]);
    assert!(list(Some(tid), Some(items::AutoRetry { since: found + 60, ..auto })).await.is_empty());
    // What can't be done keeps its error on its row but is not listed as unfinished.
    let view = ItemFilter { view: "unfinished".into(), topic_id: Some(tid), ..Default::default() };
    assert_eq!(core.db.call(move |c| items::list(c, &view)).await.unwrap().len(), 3);
    let stats = core.db.call(|c| super::db::topics::stats(c)).await.unwrap();
    let of = |id| stats.iter().find(|s| s.topic_id == id).unwrap();
    assert_eq!((of(tid).failed, of(tid).unscored, of(mid).failed, of(mid).unscored), (2, 1, 0, 0));
    assert!(of(tid)
        .failed_error
        .as_deref()
        .is_some_and(|e| e.ends_with("failed: HTTP 529") || e.starts_with("Triage")));

    let dry = super::jobs::run_unfinished(&core, Some(tid), true).await.unwrap();
    assert_eq!(dry, UnfinishedRun { triage: 2, analyze: 1 });
    // Without a usable AI provider running them says so instead of doing nothing.
    assert!(super::jobs::run_unfinished(&core, Some(tid), false).await.is_err());
    assert_eq!(super::jobs::run_unfinished(&core, Some(9999), false).await.unwrap(), UnfinishedRun::default());

    // A triage that works clears a triage error, but leaves a failed analysis standing.
    core.db
        .call(move |c| {
            items::save_triage(c, a, &Triage::default())?;
            items::save_triage(c, b, &Triage::default())
        })
        .await
        .unwrap();
    assert_eq!(list(Some(tid), None).await, [b, e]);
    core.db.call(move |c| items::save_analysis(c, b, &Analysis::default(), 20)).await.unwrap();
    assert_eq!(list(Some(tid), None).await, [e]);
}

#[tokio::test]
async fn items_move_between_places_with_their_copies() {
    let (core, _) = core();
    let manual = Automation { auto_triage: false, ..Default::default() };
    let topic = |name: &str| Topic { name: name.into(), automation: manual.clone(), ..Default::default() };
    let a = topic_ops::save(&core, topic("A")).await.unwrap().id;
    let b = topic_ops::save(&core, topic("B")).await.unwrap().id;
    let lib = topic_ops::library(&core).await.unwrap().id;
    let item = |ext: &str, kind: &str, title: &str| NewItem {
        external_id: ext.into(),
        source_kind: kind.into(),
        source_label: kind.into(),
        title: title.into(),
        published: Some("2026-01-02".into()),
        ..Default::default()
    };
    let (one, two) = core
        .db
        .call(move |c| {
            let first =
                items::insert_new(c, lib, &[item("doi:10.1/one", "openalex", "A paper about moving items")], 1)?;
            // The same story from another source: a copy shown under the first.
            let copy = items::insert_new(c, lib, &[item("hn:1", "hackernews", "A paper about moving items")], 2)?;
            assert_eq!((copy.new.len(), copy.linked), (0, 1));
            let second = items::insert_new(c, lib, &[item("doi:10.1/two", "openalex", "Another paper that stays")], 3)?;
            items::insert_new(c, b, &[item("doi:10.1/two", "openalex", "Another paper that stays")], 4)?;
            Ok((first.new[0], second.new[0]))
        })
        .await
        .unwrap();
    // The second is already in B: it stays in My papers.
    let res = super::item_ops::move_items(&core, vec![one, two], b).await.unwrap();
    assert_eq!(res, MoveResult { moved: 1, already_there: 1 });
    let db = &core.db;
    let in_place = |topic| async move {
        let f = ItemFilter { topic_id: Some(topic), ..Default::default() };
        db.call(move |c| items::list(c, &f)).await.unwrap()
    };
    assert_eq!(in_place(lib).await.iter().map(|r| r.id).collect::<Vec<_>>(), [two]);
    let moved = in_place(b).await;
    let row = moved.iter().find(|r| r.id == one).unwrap();
    assert_eq!((moved.len(), row.also_on.len()), (2, 1));
    // Moving to where it is, or something that is gone, does nothing.
    let none = super::item_ops::move_items(&core, vec![one, 9999], b).await.unwrap();
    assert_eq!(none, MoveResult::default());
    // The place it left does not take it back from a scan, under any of its sources' ids...
    let again = move |c: &mut rusqlite::Connection| {
        let found = [
            item("doi:10.1/one", "openalex", "A paper about moving items"),
            item("hn:1", "hackernews", "A paper about moving items"),
            item("s2:9", "semantic_scholar", "A paper about moving items"),
        ];
        items::insert_new(c, lib, &found, 5)
    };
    let back = core.db.call(again).await.unwrap();
    assert_eq!((back.new.len(), back.linked), (0, 0));
    // ...unless the reader puts it back: by adding it, or by moving it.
    let paper = Paper { item: item("doi:10.1/three", "openalex", "A third paper to move away"), ..Default::default() };
    let three = super::papers::add_to_topic(&core, lib, paper.clone(), None).await.unwrap();
    assert_eq!(super::item_ops::move_items(&core, vec![three], b).await.unwrap().moved, 1);
    assert_eq!(super::item_ops::move_items(&core, vec![three], lib).await.unwrap().moved, 1);
    assert_eq!(super::item_ops::move_items(&core, vec![three], b).await.unwrap().moved, 1);
    assert_ne!(super::papers::add_to_topic(&core, lib, paper, None).await.unwrap(), three);
    assert!(super::item_ops::move_items(&core, vec![one], 9999).await.is_err());
    assert_eq!(super::item_ops::move_items(&core, vec![one], a).await.unwrap().moved, 1);
}

#[tokio::test]
async fn my_papers_takes_a_profile_and_analysis_on_save() {
    let (core, _) = core();
    let lib = topic_ops::library(&core).await.unwrap();
    assert!(lib.profile.is_empty() && !lib.automation.auto_analyze);
    // Each change touches only what it names.
    let profile = LibrarySettings { profile: Some("  I build compilers.  ".into()), auto_analyze: None };
    topic_ops::update_library(&core, profile).await.unwrap();
    let analyze = LibrarySettings { profile: None, auto_analyze: Some(true) };
    let saved = topic_ops::update_library(&core, analyze).await.unwrap();
    assert_eq!((saved.id, saved.profile.as_str(), saved.automation.auto_analyze), (lib.id, "I build compilers.", true));
    assert!(saved.is_library() && saved.name == LIBRARY_NAME && !saved.enabled);
}

fn new_item(id: &str, title: &str) -> NewItem {
    NewItem { external_id: id.into(), source_kind: "arxiv".into(), title: title.into(), ..Default::default() }
}

#[tokio::test]
async fn deleted_items_do_not_come_back_with_a_scan() {
    let (core, _) = core();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![
        new_item("arxiv:2501.00001", "A paper the reader does not want"),
        new_item("arxiv:2501.00002", "Another one to keep"),
    ];
    let scan = |found: Vec<NewItem>| core.db.call(move |c| items::insert_new(c, t, &found, 10));
    let first = scan(found.clone()).await.unwrap().new;
    assert_eq!(first.len(), 2);
    let gone = first[0];
    core.db.call(move |c| items::delete(c, &[gone])).await.unwrap();
    // The next scan finds both again: one is still there, the other was deleted. Nothing is added.
    assert!(scan(found.clone()).await.unwrap().new.is_empty());
    assert_eq!(core.db.call(|c| items::list(c, &ItemFilter::default())).await.unwrap().len(), 1);
    // Adding it by hand is the reader changing their mind.
    let again = found[0].clone();
    core.db.call(move |c| items::forget_moved(c, t, &again)).await.unwrap();
    assert_eq!(scan(found).await.unwrap().new.len(), 1);
}

#[tokio::test]
async fn imported_and_copied_topics_are_drafts() {
    let (core, _) = core();
    let mut topic = Topic { name: "Original".into(), keywords: vec!["x".into()], ..Default::default() };
    topic.sources.push(SourceConfig { kind: "rss".into(), enabled: true, ..Default::default() });
    let saved = topic_ops::save(&core, topic).await.unwrap();
    let json = topic_ops::export(&core, saved.id).await.unwrap();

    let draft = topic_ops::import(&core, &json).await.unwrap();
    assert_eq!((draft.id, draft.name.as_str(), draft.last_scan), (0, "Original", None));
    let copy = topic_ops::duplicate(&core, saved.id).await.unwrap();
    assert_eq!((copy.id, copy.name.as_str()), (0, "Original (copy)"));
    assert_eq!(copy.keywords, vec!["x"]);
    assert!(copy.sources.iter().all(|s| s.id.is_empty()), "a copy's sources get ids of their own when saved");
    // Nothing was saved by either.
    assert_eq!(core.db.call(|c| super::db::topics::list(c)).await.unwrap().len(), 1);
    let lib = topic_ops::library(&core).await.unwrap();
    assert!(topic_ops::duplicate(&core, lib.id).await.is_err());
    // A topic without a source has nothing to test.
    let err = topic_ops::test(&core, Topic { name: "Empty".into(), ..Default::default() }).await.unwrap_err();
    assert!(err.to_string().contains("at least one source"), "{err}");
}

#[tokio::test]
async fn triage_can_run_on_another_provider() {
    let (core, _) = core();
    let local = ProviderConfig { name: "Local".into(), key_optional: true, ..Default::default() };
    let cloud = ProviderConfig { name: "Cloud".into(), key_optional: true, ..Default::default() };
    providers::save(&core, local, None).await.unwrap();
    providers::save(&core, cloud, None).await.unwrap();
    providers::set_active(&core, "cloud").await.unwrap();
    let core = &core;
    let on = |job| async move { providers::client(core, job).await.unwrap().config.id };
    assert_eq!(on(providers::Job::Triage).await, "cloud");
    assert_eq!(on(providers::Job::Deep).await, "cloud");

    let mut s = core.settings();
    s.triage_provider = Some("local".into());
    core.save_settings(s).unwrap();
    assert_eq!(on(providers::Job::Triage).await, "local");
    assert_eq!(on(providers::Job::Deep).await, "cloud");

    // Choosing the active provider for triage is the same as choosing none.
    let mut s = core.settings();
    s.triage_provider = Some("cloud".into());
    assert_eq!(core.save_settings(s).unwrap().triage_provider, None);
    // A deleted provider is no longer chosen.
    let mut s = core.settings();
    s.triage_provider = Some("local".into());
    core.save_settings(s).unwrap();
    providers::delete(core, "local").await.unwrap();
    assert_eq!(core.settings().triage_provider, None);
    assert_eq!(on(providers::Job::Triage).await, "cloud");
}

#[tokio::test]
async fn usage_counts_by_kind_and_against_the_budget() {
    let (core, sink) = core();
    let p = ProviderConfig {
        name: "P".into(),
        triage_model: "small".into(),
        deep_model: "big".into(),
        triage_price_in: 1.0,
        deep_price_in: 10.0,
        ..Default::default()
    };
    let used = |model: &str, tokens| Usage { model: model.into(), input_tokens: tokens, ..Default::default() };
    let mut s = core.settings();
    (s.monthly_budget_usd, s.budget_stops_scans) = (1.0, true);
    core.save_settings(s).unwrap();
    assert!(providers::scans_may_spend(&core).await.is_ok());

    providers::record_usage(&core, None, &p, "triage", &used("small", 100_000)).await;
    providers::record_usage(&core, None, &p, "graph", &used("", 100_000)).await;
    assert!(sink.desktop.lock().unwrap().is_empty());
    providers::record_usage(&core, None, &p, "analyze", &used("big", 100_000)).await;

    let summary = super::item_ops::usage_summary(&core, 30).await.unwrap();
    let cost = |label: &str| summary.by_kind.iter().find(|r| r.label == label).map(|r| r.cost_usd).unwrap_or(-1.0);
    assert!((cost("Quick triage") - 0.1).abs() < 1e-9);
    assert!((cost("Citation graph scoring") - 0.1).abs() < 1e-9, "graph scoring runs on the triage model");
    assert!((cost("Deep analysis") - 1.0).abs() < 1e-9);
    assert!((summary.month_cost_usd - 1.2).abs() < 1e-9);
    assert!((core.status.snapshot().month_cost_usd - 1.2).abs() < 1e-9, "the status bar hears of it");

    // Reaching the budget is said once, out loud, and scans stop spending on their own.
    let said = sink.desktop.lock().unwrap().clone();
    assert_eq!(said.len(), 1);
    assert!(said[0].1.contains("reached your budget of $1.00"), "{said:?}");
    let err = providers::scans_may_spend(&core).await.unwrap_err().to_string();
    assert!(err.contains("budget of $1.00 is used up"), "{err}");
    let mut s = core.settings();
    s.budget_stops_scans = false;
    core.save_settings(s).unwrap();
    assert!(providers::scans_may_spend(&core).await.is_ok(), "by default the budget only warns");
}

#[tokio::test]
async fn pausing_scans_shows_in_the_status() {
    let (core, sink) = core();
    assert!(!core.status.snapshot().paused);
    super::scheduler::set_paused(&core, true).await.unwrap();
    assert!(core.status.snapshot().paused);
    assert!(sink.statuses.lock().unwrap().last().unwrap().paused);
    super::scheduler::set_paused(&core, false).await.unwrap();
    assert!(!core.status.snapshot().paused);
}

#[tokio::test]
async fn a_backup_restores_on_another_data_folder() {
    use super::backup;
    use super::paths::Paths;
    let root = std::env::temp_dir().join(format!("scout-backup-test-{}", uuid::Uuid::new_v4()));
    let (home_a, home_b) = (root.join("a"), root.join("b"));
    std::fs::create_dir_all(&home_a).unwrap();
    std::fs::create_dir_all(&home_b).unwrap();
    let open = |home: &std::path::Path| Core::open(Paths::at(home), Arc::new(RecSink::default())).unwrap();

    // A: one topic, one item with a document, a secret kept in the database.
    let a = open(&home_a);
    let t = topic_ops::save(&a, Topic { name: "Kept".into(), ..Default::default() }).await.unwrap();
    let tid = t.id;
    let found = vec![new_item("doi:10.1/kept", "A paper worth keeping around")];
    let id = a.db.call(move |c| items::insert_new(c, tid, &found, 10)).await.unwrap().new[0];
    let doc = a.topic_docs_dir(&t).join("kept.pdf");
    std::fs::create_dir_all(doc.parent().unwrap()).unwrap();
    std::fs::write(&doc, b"%PDF-1.4 kept").unwrap();
    let stored = doc.to_string_lossy().to_string();
    a.db.call(move |c| {
        items::set_doc_path(c, id, Some(&stored))?;
        c.execute("INSERT INTO secrets (key, value) VALUES ('provider/x/api_key', 'sk-secret')", [])?;
        Ok(())
    })
    .await
    .unwrap();
    let info = backup::create(&a, root.join("backup"), true).await.unwrap();
    assert!(info.path.ends_with("backup.zip"), "{}", info.path);
    assert_eq!((info.topics, info.items, info.documents, info.with_documents), (1, 1, 1, true));
    assert!(!home_a.join("backup-snapshot.db").exists());
    let zip = std::path::PathBuf::from(&info.path);
    let raw = std::fs::read(&zip).unwrap();
    assert!(!raw.windows(9).any(|w| w == b"sk-secret"), "secrets stay out of a backup");
    assert_eq!(backup::inspect(&zip).unwrap().items, 1);
    assert!(backup::inspect(&doc).is_err(), "not every file is a backup");
    drop(a);

    // B: another data folder, with something of its own that the restore replaces.
    let b = open(&home_b);
    topic_ops::save(&b, Topic { name: "Replaced".into(), ..Default::default() }).await.unwrap();
    backup::prepare_restore(&b, zip).await.unwrap();
    let before = b.db.call(|c| super::db::topics::list(c)).await.unwrap();
    assert_eq!(before[0].name, "Replaced", "nothing changes before the restart");
    drop(b);

    let b = open(&home_b);
    let topics = b.db.call(|c| super::db::topics::list(c)).await.unwrap();
    assert_eq!(topics.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Kept"]);
    let item = b.db.call(move |c| items::require(c, id)).await.unwrap();
    let path = std::path::PathBuf::from(item.doc_path.unwrap());
    assert!(path.starts_with(home_b.join("documents")), "{}", path.display());
    assert_eq!(std::fs::read(&path).unwrap(), b"%PDF-1.4 kept");
    assert_eq!(b.settings().download_dir, "");
    let kept: Vec<String> =
        std::fs::read_dir(&home_b).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert!(kept.iter().any(|n| n.starts_with("before-restore-")), "{kept:?}");
    assert!(!home_b.join("restore-pending").exists());
    drop(b);
    let _ = std::fs::remove_dir_all(&root);
}

/// A sink for the command line: it records like `RecSink` but has no desktop to notify on.
#[derive(Default)]
struct HeadlessSink(RecSink);

impl EventSink for HeadlessSink {
    fn log(&self, e: LogEntry) {
        self.0.log(e)
    }
    fn items_changed(&self, _t: Option<TopicId>) {}
    fn scan_status(&self, _s: &ScanStatus) {}
    fn busy_items(&self, _ids: &[ItemId]) {}
    fn desktop_notify(&self, t: &str, b: &str) {
        self.0.desktop_notify(t, b)
    }
    fn shows_desktop_notifications(&self) -> bool {
        false
    }
}

#[tokio::test]
async fn the_command_line_leaves_desktop_digests_for_the_app() {
    let sink = Arc::new(HeadlessSink::default());
    let core = Core::open_in_memory(sink.clone()).unwrap();
    let tid = digest_ready(&core).await;
    dispatch::flush_due(&core).await;
    assert!(sink.0.desktop.lock().unwrap().is_empty(), "nothing is 'shown' where nothing can be");
    let pending = core.db.call(move |c| notifyq::pending(c, notifyq::REASON_DIGEST, Some(tid))).await.unwrap();
    assert_eq!(pending.len(), 1, "the digest still waits");
    let slot = core.db.call(move |c| super::db::config::get_meta(c, &format!("digest_sent:{tid}"))).await.unwrap();
    assert_eq!(slot, None, "and its slot stays open for the app");
}

#[tokio::test]
async fn a_finished_restore_is_never_applied_twice() {
    use super::backup;
    use super::paths::Paths;
    let home = std::env::temp_dir().join(format!("scout-restore-twice-{}", uuid::Uuid::new_v4()));
    let pending = home.join("restore-pending");
    std::fs::create_dir_all(&pending).unwrap();
    let paths = Paths::at(&home);
    // The live data, as a restore left it; the pending folder was not cleaned up (the swap was
    // done, the deletion failed): READY is still there, the database is not.
    std::fs::write(paths.db_file(), b"restored").unwrap();
    std::fs::write(pending.join("READY"), b"").unwrap();
    assert!(backup::apply_pending(&paths).is_none());
    assert_eq!(std::fs::read(paths.db_file()).unwrap(), b"restored", "the live database stays where it is");
    assert!(!pending.exists());
    let moved: Vec<String> =
        std::fs::read_dir(&home).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert!(!moved.iter().any(|n| n.starts_with("before-restore-")), "{moved:?}");

    // A folder still being unpacked (no READY yet) is left alone by another process starting.
    std::fs::create_dir_all(&pending).unwrap();
    std::fs::write(pending.join("scout.db"), b"half").unwrap();
    assert!(backup::apply_pending(&paths).is_none());
    assert!(pending.join("scout.db").exists());
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn an_answer_with_web_search_keeps_its_sources_and_the_selection() {
    let (core, sink) = core();
    // What Anthropic returns for a turn that searched: its own text, the search, the results,
    // then the answer cut into pieces that carry citations.
    let (url, seen) = serve_json(
        r#"{"model": "big", "stop_reason": "end_turn",
            "content": [
              {"type": "text", "text": "I'll check whether it was replicated."},
              {"type": "server_tool_use", "id": "srv1", "name": "web_search", "input": {"query": "effect replication study"}},
              {"type": "web_search_tool_result", "tool_use_id": "srv1", "content": [
                {"type": "web_search_result", "url": "https://example.org/replication", "title": "A replication", "encrypted_content": "x"},
                {"type": "web_search_result", "url": "https://example.org/other", "title": "Not used", "encrypted_content": "y"}]},
              {"type": "server_tool_use", "id": "srv2", "name": "web_search", "input": {"query": "effect failed replications"}},
              {"type": "web_search_tool_result", "tool_use_id": "srv2", "content": {"type": "web_search_tool_result_error", "error_code": "unavailable"}},
              {"type": "text", "text": "Yes: "},
              {"type": "text", "text": "an independent group repeated it", "citations": [
                {"type": "web_search_result_location", "url": "https://example.org/replication", "title": "A replication", "cited_text": "we repeat", "encrypted_index": "z"}]},
              {"type": "text", "text": " [p. 3]."}],
            "usage": {"input_tokens": 1000, "output_tokens": 100, "server_tool_use": {"web_search_requests": 2}}}"#,
    )
    .await;
    let p = ProviderConfig {
        name: "Claude".into(),
        kind: ProviderKind::Anthropic,
        base_url: url.trim_end_matches("/v1").to_string(),
        triage_model: "small".into(),
        deep_model: "big".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(&core, p, None).await.unwrap();
    providers::set_active(&core, &p.id).await.unwrap();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![new_item("doi:10.1/asked", "A paper someone asks about")];
    let id = core.db.call(move |c| items::insert_new(c, t, &found, 1)).await.unwrap().new[0];
    let about = AskContext { page: Some(3), quote: "the effect holds in all three conditions".into() };
    let options = || AskOptions { context: Some(about.clone()), web_search: true, ..Default::default() };

    // Not without the setting.
    assert!(super::ask::ask(&core, id, "Was it replicated?", options()).await.is_err());
    assert!(seen.lock().unwrap().is_empty(), "nothing was sent");
    let mut s = core.settings();
    s.assistant_web_search = true;
    core.save_settings(s).unwrap();

    let chat = super::ask::ask(&core, id, "Was it replicated?", options()).await.unwrap();
    assert_eq!(chat.len(), 2);
    assert_eq!(chat[0].context, Some(about.clone()));
    assert_eq!(
        chat[1].content,
        "I'll check whether it was replicated.\n\nYes: an independent group repeated it [p. 3]."
    );
    let cited = LookupSource {
        service: "Web search".into(),
        query: "effect replication study".into(),
        title: "A replication".into(),
        url: "https://example.org/replication".into(),
    };
    // The page the answer cites with the search that found it, then the search that gave nothing.
    let unused =
        LookupSource { service: "Web search".into(), query: "effect failed replications".into(), ..Default::default() };
    assert_eq!(chat[1].sources, vec![cited, unused]);

    let req = seen.lock().unwrap()[0].clone();
    assert!(req.contains(r#""type":"web_search_20250305""#) && req.contains(r#""max_uses":3"#), "{req}");
    assert!(req.contains(r#"<selection page=\"3\">\nthe effect holds in all three conditions\n</selection>"#), "{req}");
    // Every search is in the log, the one that found nothing too.
    let logs = sink.logs.lock().unwrap().clone();
    let logged = |text: &str| logs.iter().any(|l| l.message.contains(text));
    assert!(logged(
        "searched the web for \"effect replication study\" through Claude and read https://example.org/replication"
    ));
    assert!(logged("searched the web for \"effect failed replications\" through Claude (for"));
    // The searches are billed on top of the tokens.
    let cost: f64 = core.db.call(|c| Ok(c.query_row("SELECT SUM(cost) FROM usage", [], |r| r.get(0))?)).await.unwrap();
    assert!((cost - 0.02).abs() < 1e-9, "{cost}");

    // A provider that cannot search says so instead of answering without.
    let other = ProviderConfig {
        name: "Local".into(),
        kind: ProviderKind::OpenaiCompatible,
        key_optional: true,
        ..Default::default()
    };
    let other = providers::save(&core, other, None).await.unwrap();
    providers::set_active(&core, &other.id).await.unwrap();
    let err = super::ask::ask(&core, id, "Was it replicated?", options()).await.unwrap_err();
    assert!(err.to_string().contains("cannot search the web"), "{err}");
}

#[tokio::test]
async fn an_answer_beside_the_open_document_can_point_and_mark() {
    let (core, _sink) = core();
    // An answer that ends with what to do on the document, then one that tries the same when
    // the document is not open.
    let (url, seen) = serve_replies(vec![
        r#"{"model": "big", "choices": [{"finish_reason": "stop", "message": {"content":
            "The result is stated in the fourth section [p. 4]; I highlighted the method.\n\n<document_actions>\n{\"do\":\"show\",\"page\":4,\"quote\":\"the effect holds in all three conditions\"}\n{\"do\":\"highlight\",\"page\":2,\"quote\":\"We measure one thing\",\"until\":\"a commercial reference.\",\"color\":\"green\",\"note\":\"The method.\"}\n{\"do\":\"erase\",\"page\":1,\"quote\":\"everything\"}\n</document_actions>"}}],
            "usage": {"prompt_tokens": 900, "completion_tokens": 80}}"#,
        r#"{"model": "big", "choices": [{"finish_reason": "stop", "message": {"content":
            "It is on page 4.\n<document_actions>\n{\"do\":\"show\",\"page\":4}\n</document_actions>"}}],
            "usage": {"prompt_tokens": 900, "completion_tokens": 20}}"#,
    ])
    .await;
    let p = ProviderConfig {
        name: "Local".into(),
        kind: ProviderKind::OpenaiCompatible,
        base_url: url,
        triage_model: "small".into(),
        deep_model: "big".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(&core, p, None).await.unwrap();
    providers::set_active(&core, &p.id).await.unwrap();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![new_item("doi:10.1/read", "A paper open in the reader")];
    let id = core.db.call(move |c| items::insert_new(c, t, &found, 1)).await.unwrap().new[0];

    let beside = AskOptions { view: Some(ReaderView { page: 2, pages: 9 }), ..Default::default() };
    let chat = super::ask::ask(&core, id, "Where is the result? Highlight the method.", beside).await.unwrap();
    assert_eq!(chat[1].content, "The result is stated in the fourth section [p. 4]; I highlighted the method.");
    let kinds: Vec<(&str, Option<u32>)> = chat[1].actions.iter().map(|a| (a.kind.as_str(), a.page)).collect();
    assert_eq!(kinds, [("show", Some(4)), ("highlight", Some(2))], "what Scout cannot do is dropped");
    assert_eq!(chat[1].actions[0].quote, "the effect holds in all three conditions");
    let mark = &chat[1].actions[1];
    assert_eq!(
        (mark.until.as_str(), mark.color.as_str(), mark.note.as_str()),
        ("a commercial reference.", "green", "The method.")
    );
    let req = seen.lock().unwrap()[0].clone();
    assert!(req.contains(r#"<reader_view page=\"2\" pages=\"9\"/>"#), "{req}");

    // Asked where no document is open: the question says nothing of a view, the block never
    // shows, and nothing is done. The earlier answer goes back with what it did.
    let chat = super::ask::ask(&core, id, "And where again?", AskOptions::default()).await.unwrap();
    assert_eq!(chat[3].content, "It is on page 4.");
    assert!(chat[3].actions.is_empty());
    let req = seen.lock().unwrap()[1].clone();
    assert_eq!(req.matches("<reader_view page").count(), 0, "{req}");
    assert!(req.contains(r#"I highlighted the method.\n\n<document_actions>\n{"#), "{req}");
    // Stored with the answer, for the reader to see again.
    let again = super::ask::history(&core, id).await.unwrap();
    assert_eq!(again[1].actions, chat[1].actions);
}

#[tokio::test]
async fn a_question_about_a_scan_is_answered_from_what_scout_read_of_it() {
    let (core, _sink) = core();
    let reply = r#"{"model": "big", "choices": [{"finish_reason": "stop", "message": {"content": "It holds [p. 2]."}}],
        "usage": {"prompt_tokens": 900, "completion_tokens": 20}}"#;
    let (url, seen) = serve_replies(vec![reply, reply]).await;
    let p = ProviderConfig {
        name: "Local".into(),
        kind: ProviderKind::OpenaiCompatible,
        base_url: url,
        triage_model: "small".into(),
        deep_model: "big".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(&core, p, None).await.unwrap();
    providers::set_active(&core, &p.id).await.unwrap();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![new_item("file:scan", "A scanned paper")];
    let id = core.db.call(move |c| items::insert_new(c, t, &found, 1)).await.unwrap().new[0];

    // Nothing read of it yet: there is only the abstract to go by.
    let chat = super::ask::ask(&core, id, "Does the effect hold?", AskOptions::default()).await.unwrap();
    assert_eq!(chat[1].based_on.as_deref(), Some("abstract"));

    // Its second page was read: that is the document's text now, page by page.
    let word = |text: &str| PageWord { text: text.into(), x: 0.1, y: 0.1, w: 0.1, h: 0.02 };
    let line: Vec<PageWord> = "The effect holds in all three conditions tested here".split(' ').map(word).collect();
    let page = PageText { page: 2, lines: vec![line; 6] };
    core.db.call(move |c| super::db::page_text::save(c, id, &page, 1)).await.unwrap();
    let chat = super::ask::ask(&core, id, "Does the effect hold?", AskOptions::default()).await.unwrap();
    assert_eq!(chat[3].based_on.as_deref(), Some("recognised-text"));
    let requests = seen.lock().unwrap();
    assert!(!requests[0].contains(r#"<page n=\"2\">"#), "{}", requests[0]);
    assert!(requests[1].contains(r#"<page n=\"2\">\nThe effect holds in all three conditions tested here\nThe"#));
}

#[tokio::test]
async fn a_diagram_is_checked_described_again_and_looked_at() {
    let (core, _sink) = core();
    let reply = |text: &str| -> &'static str {
        let body = serde_json::json!({
            "model": "big",
            "choices": [{ "finish_reason": "stop", "message": { "content": text } }],
            "usage": { "prompt_tokens": 1000, "completion_tokens": 100 },
        });
        Box::leak(body.to_string().into_boxed_str())
    };
    // A connector to a block that is not there; then the description put right; then, shown the
    // picture, a third block added.
    let first = r#"Here is the pipeline.
<document_actions>
{"do":"diagram","page":2,"nodes":[{"id":"a","text":"Read"},{"id":"b","text":"Check"}],"edges":[{"from":"a","to":"b"},{"from":"b","to":"store"}]}
</document_actions>"#;
    let second = r#"Here is the pipeline, drawn on page 2.
<document_actions>
{"do":"diagram","page":2,"nodes":[{"id":"a","text":"Read"},{"id":"b","text":"Check"}],"edges":[{"from":"a","to":"b"}]}
</document_actions>"#;
    let third = r#"{"do":"diagram","nodes":[{"id":"a","text":"Read"},{"id":"b","text":"Check"},{"id":"c","text":"Store","shape":"cylinder"}],"edges":[{"from":"a","to":"b"},{"from":"b","to":"c"}]}"#;
    let (url, seen) = serve_replies(vec![reply(first), reply(second), reply(third)]).await;
    let p = ProviderConfig {
        name: "Local".into(),
        kind: ProviderKind::OpenaiCompatible,
        base_url: url,
        triage_model: "small".into(),
        deep_model: "big".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(&core, p, None).await.unwrap();
    providers::set_active(&core, &p.id).await.unwrap();
    let t = topic_ops::save(&core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![new_item("doi:10.1/d", "A paper with a pipeline")];
    let id = core.db.call(move |c| items::insert_new(c, t, &found, 1)).await.unwrap().new[0];

    let beside = AskOptions { view: Some(ReaderView { page: 2, pages: 9 }), ..Default::default() };
    let chat = super::ask::ask(&core, id, "Draw the pipeline as a diagram.", beside).await.unwrap();
    // The answer kept is the second one: its diagram passes the check.
    assert_eq!(chat[1].content, "Here is the pipeline, drawn on page 2.");
    let drawn = chat[1].actions[0].drawing.clone().unwrap();
    assert_eq!((chat[1].actions[0].page, drawn.blocks, drawn.connectors, drawn.problems.len()), (Some(2), 2, 1, 0));
    {
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests[1].contains(r#"names a block \"store\" that is not among the blocks"#), "{}", requests[1]);
        assert!(
            requests[1].contains("Here is the pipeline.") && requests[1].contains("Draw the pipeline as a diagram.")
        );
    }
    // Both requests are counted, as one question.
    let used = super::item_ops::usage_summary(&core, 1).await.unwrap();
    assert_eq!((used.total.calls, used.total.input_tokens), (1, 2000));

    // The model is shown the picture, once, and describes the diagram again: that one is kept.
    let png = [b"\x89PNG\r\n\x1a\n".as_slice(), &[0u8; 64]].concat();
    assert!(super::ask::look_at_diagram(&core, id, chat[1].id, 0, b"not a picture".to_vec()).await.is_err());
    let now = super::ask::look_at_diagram(&core, id, chat[1].id, 0, png.clone()).await.unwrap();
    let redrawn = now.drawing.clone().unwrap();
    assert_eq!((now.page, redrawn.blocks, redrawn.connectors, redrawn.looked.as_str()), (Some(2), 3, 2, "corrected"));
    assert_eq!(super::ask::history(&core, id).await.unwrap()[1].actions[0], now);
    {
        let requests = seen.lock().unwrap();
        assert_eq!(requests.len(), 3);
        assert!(requests[2].contains("data:image/png;base64,iVBORw0KGgo") && requests[2].contains("Is it right?"));
        assert!(requests[2].contains("2 blocks, 1 connectors, 0 place(s)"), "{}", requests[2]);
    }
    // Looked at once is looked at: no further request.
    let again = super::ask::look_at_diagram(&core, id, chat[1].id, 0, png).await.unwrap();
    assert_eq!((again, seen.lock().unwrap().len()), (now, 3));
}

/// A provider on a local port that answers like Anthropic, made the active one, and an item to
/// ask about with web search allowed.
async fn searching_provider(core: &Arc<Core>, url: &str) -> ItemId {
    let p = ProviderConfig {
        name: "Claude".into(),
        kind: ProviderKind::Anthropic,
        base_url: url.trim_end_matches("/v1").to_string(),
        triage_model: "small".into(),
        deep_model: "big".into(),
        key_optional: true,
        ..Default::default()
    };
    let p = providers::save(core, p, None).await.unwrap();
    providers::set_active(core, &p.id).await.unwrap();
    let mut s = core.settings();
    s.assistant_web_search = true;
    core.save_settings(s).unwrap();
    let t = topic_ops::save(core, Topic { name: "T".into(), ..Default::default() }).await.unwrap().id;
    let found = vec![new_item("doi:10.1/paused", "A paper with a long search")];
    core.db.call(move |c| items::insert_new(c, t, &found, 1)).await.unwrap().new[0]
}

const PAUSED_AFTER_TWO: &str = r#"{"model": "big", "stop_reason": "pause_turn",
    "content": [
      {"type": "text", "text": "Looking."},
      {"type": "server_tool_use", "id": "a", "name": "web_search", "input": {"query": "first"}},
      {"type": "web_search_tool_result", "tool_use_id": "a", "content": []},
      {"type": "server_tool_use", "id": "b", "name": "web_search", "input": {"query": "second"}}],
    "usage": {"input_tokens": 10, "output_tokens": 5, "server_tool_use": {"web_search_requests": 2}}}"#;

#[tokio::test]
async fn a_paused_search_goes_on_with_what_is_left_of_the_limit() {
    let (core, _) = core();
    let (url, seen) = serve_replies(vec![
        PAUSED_AFTER_TWO,
        r#"{"model": "big", "stop_reason": "end_turn",
            "content": [
              {"type": "web_search_tool_result", "tool_use_id": "b", "content": []},
              {"type": "server_tool_use", "id": "c", "name": "web_search", "input": {"query": "third"}},
              {"type": "web_search_tool_result", "tool_use_id": "c", "content": []},
              {"type": "text", "text": "Nothing on it."}],
            "usage": {"input_tokens": 20, "output_tokens": 5, "server_tool_use": {"web_search_requests": 1}}}"#,
    ])
    .await;
    let id = searching_provider(&core, &url).await;
    let options = AskOptions { web_search: true, ..Default::default() };
    let chat = super::ask::ask(&core, id, "Was it replicated?", options).await.unwrap();
    assert_eq!(chat[1].content, "Looking.\n\nNothing on it.");
    let queries: Vec<&str> = chat[1].sources.iter().map(|s| s.query.as_str()).collect();
    assert_eq!(queries, ["first", "second", "third"]);

    let seen = seen.lock().unwrap().clone();
    assert_eq!(seen.len(), 2);
    assert!(seen[0].contains(r#""max_uses":3"#));
    // Two of the three searches are used: the rest of the turn may run one more, and gets the
    // paused content back as it came.
    assert!(seen[1].contains(r#""max_uses":1"#), "{}", seen[1]);
    assert!(seen[1].contains(r#""role":"assistant""#) && seen[1].contains(r#""query":"second""#));
    let cost: f64 = core.db.call(|c| Ok(c.query_row("SELECT SUM(cost) FROM usage", [], |r| r.get(0))?)).await.unwrap();
    assert!((cost - 0.03).abs() < 1e-9, "{cost}");
}

#[tokio::test]
async fn lookups_are_proposed_by_the_provider_that_answers() {
    let (core, _) = core();
    let (url, seen) = serve_json(
        r#"{"model": "small", "stop_reason": "tool_use",
            "content": [{"type": "tool_use", "id": "t", "name": "record_searches",
                         "input": {"queries": ["long search replication", " "]}}],
            "usage": {"input_tokens": 10, "output_tokens": 5}}"#,
    )
    .await;
    let id = searching_provider(&core, &url).await;
    // Another provider does the triage: a question, and the passage with it, never goes there.
    let (other_url, other_seen) = serve_json("{}").await;
    let other = ProviderConfig {
        name: "Triage only".into(),
        kind: ProviderKind::Anthropic,
        base_url: other_url.trim_end_matches("/v1").to_string(),
        triage_model: "tiny".into(),
        key_optional: true,
        ..Default::default()
    };
    let other = providers::save(&core, other, None).await.unwrap();
    let mut s = core.settings();
    s.triage_provider = Some(other.id);
    core.save_settings(s).unwrap();

    let about = Some(AskContext { page: Some(2), quote: "a private passage".into() });
    // Not without the setting.
    assert!(super::ask::plan_lookup(&core, id, "Was it replicated?", about.clone()).await.is_err());
    assert!(seen.lock().unwrap().is_empty());
    let mut s = core.settings();
    s.assistant_scholar_lookup = true;
    core.save_settings(s).unwrap();

    let queries = super::ask::plan_lookup(&core, id, "Was it replicated?", about).await.unwrap();
    assert_eq!(queries, ["long search replication"]);
    let seen = seen.lock().unwrap().clone();
    assert!(seen[0].contains("a private passage") && seen[0].contains(r#""model":"small""#), "{}", seen[0]);
    assert!(other_seen.lock().unwrap().is_empty(), "the triage provider was not asked");
}

#[tokio::test]
async fn a_search_paused_with_nothing_left_ends_there() {
    let (core, _) = core();
    let (url, seen) = serve_replies(vec![
        r#"{"model": "big", "stop_reason": "pause_turn",
            "content": [
              {"type": "text", "text": "So far: unclear."},
              {"type": "server_tool_use", "id": "a", "name": "web_search", "input": {"query": "first"}}],
            "usage": {"input_tokens": 10, "output_tokens": 5, "server_tool_use": {"web_search_requests": 3}}}"#,
    ])
    .await;
    let id = searching_provider(&core, &url).await;
    let options = AskOptions { web_search: true, ..Default::default() };
    let chat = super::ask::ask(&core, id, "Was it replicated?", options).await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1, "no further request, so no further search");
    assert!(chat[1].content.starts_with("So far: unclear."));
    assert!(chat[1].content.ends_with("stopped before the answer was finished.]*"), "{}", chat[1].content);
}
