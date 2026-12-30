//! Tauri commands. Names and argument names match `src/lib/api.ts`.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_opener::OpenerExt;

use crate::core::db::{annotations, briefings, config, items, logs, topics};
use crate::core::item_ops::DocTarget;
use crate::core::jobs::{self, JobKind};
use crate::core::{
    ask, backup, channel_ops, follow, graph, item_ops, ocr, papers, providers, scheduler, source_keys, topic_ops,
    updates, zotero, Core,
};
use crate::models::*;
use crate::{ai, notify, sources};

type Res<T> = Result<T, String>;
type St<'a> = State<'a, Arc<Core>>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

// ------------------------------------------------------------------ topics

#[tauri::command]
pub async fn list_topics(core: St<'_>) -> Res<Vec<Topic>> {
    core.db.call(|c| topics::list(c)).await.map_err(err)
}

/// "My papers": where papers saved without a topic are kept. Not part of `list_topics`.
#[tauri::command]
pub async fn get_library(core: St<'_>) -> Res<Topic> {
    topic_ops::library(&core).await.map_err(err)
}

/// Sets the reader profile of My papers and whether saved papers are analyzed right away.
#[tauri::command]
pub async fn save_library(core: St<'_>, settings: LibrarySettings) -> Res<Topic> {
    topic_ops::update_library(&core, settings).await.map_err(err)
}

#[tauri::command]
pub async fn get_topic(core: St<'_>, id: TopicId) -> Res<Topic> {
    core.db.call(move |c| topics::require(c, id)).await.map_err(err)
}

#[tauri::command]
pub async fn save_topic(core: St<'_>, topic: Topic) -> Res<Topic> {
    topic_ops::save(&core, topic).await.map_err(err)
}

#[tauri::command]
pub async fn delete_topic(core: St<'_>, id: TopicId) -> Res<()> {
    topic_ops::delete(&core, id).await.map_err(err)
}

#[tauri::command]
pub async fn new_topic_template(core: St<'_>) -> Res<Topic> {
    topic_ops::template(&core).await.map_err(err)
}

#[tauri::command]
pub async fn generate_topic(core: St<'_>, description: String) -> Res<Topic> {
    topic_ops::generate(&core, &description).await.map_err(err)
}

/// Drafts a new topic around a paper (not saved).
#[tauri::command]
pub async fn generate_topic_from_paper(core: St<'_>, paper: PaperRef) -> Res<TopicFromPaper> {
    topic_ops::generate_from_paper(&core, paper).await.map_err(err)
}

#[tauri::command]
pub async fn suggest_topic_changes(core: St<'_>, topic: Topic) -> Res<TopicSuggestion> {
    topic_ops::suggest(&core, topic).await.map_err(err)
}

#[tauri::command]
pub async fn topic_stats(core: St<'_>) -> Res<Vec<TopicStats>> {
    core.db.call(|c| topics::stats(c)).await.map_err(err)
}

#[tauri::command]
pub async fn export_topic(core: St<'_>, id: TopicId) -> Res<String> {
    topic_ops::export(&core, id).await.map_err(err)
}

/// Writes the topic export JSON to `path` and returns the final path.
#[tauri::command]
pub async fn export_topic_file(core: St<'_>, id: TopicId, path: String) -> Res<String> {
    let json = topic_ops::export(&core, id).await.map_err(err)?;
    let mut path = std::path::PathBuf::from(path);
    if path.extension().is_none() {
        path.set_extension("json");
    }
    tokio::fs::write(&path, json).await.map_err(|e| format!("Could not write {}: {e}", path.display()))?;
    Ok(path.display().to_string())
}

/// Reads a topic JSON file as a draft for the editor. Nothing is saved.
#[tauri::command]
pub async fn import_topic_file(core: St<'_>, path: String) -> Res<Topic> {
    let meta = tokio::fs::metadata(&path).await.map_err(|e| format!("Could not open {path}: {e}"))?;
    if meta.len() > 2 * 1024 * 1024 {
        return Err("That file is too large to be a Scout topic.".into());
    }
    let json = tokio::fs::read_to_string(&path).await.map_err(|e| format!("Could not read {path}: {e}"))?;
    topic_ops::import(&core, &json).await.map_err(err)
}

/// Reads pasted topic JSON as a draft for the editor. Nothing is saved.
#[tauri::command]
pub async fn import_topic(core: St<'_>, json: String) -> Res<Topic> {
    topic_ops::import(&core, &json).await.map_err(err)
}

/// A copy of a topic as a draft for the editor. Nothing is saved.
#[tauri::command]
pub async fn duplicate_topic(core: St<'_>, id: TopicId) -> Res<Topic> {
    topic_ops::duplicate(&core, id).await.map_err(err)
}

/// What the topic in the editor would find if scanned now. Nothing is stored.
#[tauri::command]
pub async fn test_topic(core: St<'_>, topic: Topic) -> Res<TopicTest> {
    topic_ops::test(&core, topic).await.map_err(err)
}

/// The quick triage a few items of a topic test would get. Nothing is stored.
#[tauri::command]
pub async fn test_topic_triage(core: St<'_>, topic: Topic, items: Vec<NewItem>) -> Res<Vec<TriageSample>> {
    topic_ops::test_triage(&core, topic, items).await.map_err(err)
}

// ------------------------------------------------------------------ sources

#[tauri::command]
pub async fn list_source_kinds() -> Res<Vec<SourceInfo>> {
    Ok(sources::registry())
}

#[tauri::command]
pub async fn source_keys_stored(core: St<'_>) -> Res<Vec<String>> {
    Ok(source_keys::stored(&core))
}

#[tauri::command]
pub async fn set_source_key(core: St<'_>, kind: String, key: String) -> Res<()> {
    source_keys::set(&core, &kind, key).await.map_err(err)
}

#[tauri::command]
pub async fn preview_source(core: St<'_>, kind: String, params: Value, keywords: Vec<String>) -> Res<Vec<NewItem>> {
    item_ops::preview(&core, &kind, params, keywords).await.map_err(err)
}

#[tauri::command]
pub async fn follow_targets(core: St<'_>, item_id: ItemId) -> Res<FollowTargets> {
    follow::item_targets(&core, item_id).await.map_err(err)
}

#[tauri::command]
pub async fn resolve_paper(core: St<'_>, input: String) -> Res<FollowTargets> {
    follow::resolve_paper(&core, &input).await.map_err(err)
}

#[tauri::command]
pub async fn search_authors(core: St<'_>, query: String) -> Res<Vec<FollowAuthor>> {
    follow::search_authors(&core, &query).await.map_err(err)
}

#[tauri::command]
pub async fn follow_source(
    core: St<'_>,
    topic_id: TopicId,
    kind: String,
    id: String,
    name: String,
) -> Res<FollowResult> {
    follow::follow(&core, topic_id, &kind, &id, &name).await.map_err(err)
}

#[tauri::command]
pub async fn search_papers(core: St<'_>, query: String, page: Option<u32>) -> Res<Vec<Paper>> {
    papers::search(&core, &query, page.unwrap_or(1)).await.map_err(err)
}

/// Makes a PDF on the user's computer the item's document.
#[tauri::command]
pub async fn attach_document(core: St<'_>, id: ItemId, path: String) -> Res<()> {
    papers::attach_document(&core, id, std::path::Path::new(&path)).await.map_err(err)
}

/// Moves items to another topic or to My papers. Items it already has stay where they are.
#[tauri::command]
pub async fn move_items(core: St<'_>, ids: Vec<ItemId>, topic_id: TopicId) -> Res<MoveResult> {
    item_ops::move_items(&core, ids, topic_id).await.map_err(err)
}

/// Reads a PDF the user picked or dropped and, when `online` (the default), looks it up on OpenAlex.
#[tauri::command]
pub async fn read_local_paper(core: St<'_>, path: String, online: Option<bool>) -> Res<Paper> {
    papers::open_local(&core, std::path::Path::new(&path), online.unwrap_or(true)).await.map_err(err)
}

#[tauri::command]
pub async fn add_paper(core: St<'_>, topic_id: TopicId, paper: Paper, local_path: Option<String>) -> Res<ItemId> {
    papers::add_to_topic(&core, topic_id, paper, local_path.map(Into::into)).await.map_err(err)
}

/// The citation graph around a paper, 1 to 3 levels deep, with the scores known for the topic
/// (or, with `basis` "paper", against the paper itself) when a topic is given.
#[tauri::command]
pub async fn citation_graph(
    core: St<'_>,
    topic_id: Option<TopicId>,
    seed: PaperRef,
    depth: u8,
    basis: Option<GraphBasis>,
) -> Res<CitationGraph> {
    graph::build(&core, topic_id, seed, depth, basis.unwrap_or_default()).await.map_err(err)
}

/// Adds the works citing and cited by one paper of the graph.
#[tauri::command]
pub async fn expand_graph(core: St<'_>, graph: CitationGraph, work_id: String) -> Res<CitationGraph> {
    graph::expand(&core, graph, &work_id).await.map_err(err)
}

/// Shows the graph with the scores known for the topic, or against the paper it starts from,
/// and starts scoring the other papers in the background (`scout://graph-scores`) when an AI
/// provider is set up.
#[tauri::command]
pub async fn score_graph(
    core: St<'_>,
    topic_id: TopicId,
    graph: CitationGraph,
    basis: Option<GraphBasis>,
) -> Res<GraphScoring> {
    graph::score(&core, topic_id, graph, basis.unwrap_or_default()).await.map_err(err)
}

#[tauri::command]
pub async fn stop_graph_scores() -> Res<()> {
    graph::stop_scores();
    Ok(())
}

// ------------------------------------------------------------------ items

#[tauri::command]
pub async fn list_items(core: St<'_>, filter: ItemFilter) -> Res<Vec<ItemRow>> {
    core.db.call(move |c| items::list(c, &filter)).await.map_err(err)
}

#[tauri::command]
pub async fn get_item(core: St<'_>, id: ItemId) -> Res<Item> {
    core.db.call(move |c| items::require(c, id)).await.map_err(err)
}

#[tauri::command]
pub async fn set_items_status(core: St<'_>, ids: Vec<ItemId>, status: ItemStatus) -> Res<()> {
    let topics = core
        .db
        .call(move |c| {
            items::set_status(c, &ids, status)?;
            items::topics_of(c, &ids)
        })
        .await
        .map_err(err)?;
    notify_changed(&core, &topics);
    Ok(())
}

#[tauri::command]
pub async fn set_starred(core: St<'_>, id: ItemId, starred: bool) -> Res<()> {
    let topics = core
        .db
        .call(move |c| {
            items::set_starred(c, id, starred)?;
            items::topics_of(c, &[id])
        })
        .await
        .map_err(err)?;
    notify_changed(&core, &topics);
    Ok(())
}

#[tauri::command]
pub async fn set_feedback(core: St<'_>, ids: Vec<ItemId>, feedback: Option<Feedback>) -> Res<()> {
    let topics = core
        .db
        .call(move |c| {
            items::set_feedback(c, &ids, feedback, crate::core::now())?;
            items::topics_of(c, &ids)
        })
        .await
        .map_err(err)?;
    notify_changed(&core, &topics);
    Ok(())
}

#[tauri::command]
pub async fn delete_items(core: St<'_>, ids: Vec<ItemId>) -> Res<()> {
    let (topics, docs) = core
        .db
        .call(move |c| {
            let t = items::topics_of(c, &ids)?;
            Ok((t, items::delete(c, &ids)?))
        })
        .await
        .map_err(err)?;
    // Only remove files inside Scout's documents folder.
    let root = core.documents_dir();
    for d in docs {
        let p = std::path::Path::new(&d);
        if p.starts_with(&root) {
            let _ = tokio::fs::remove_file(p).await;
        }
    }
    notify_changed(&core, &topics);
    Ok(())
}

fn notify_changed(core: &Core, topics: &[TopicId]) {
    match topics {
        [one] => core.sink.items_changed(Some(*one)),
        _ => core.sink.items_changed(None),
    }
}

#[tauri::command]
pub async fn triage_items(core: St<'_>, ids: Vec<ItemId>) -> Res<()> {
    jobs::enqueue(&core, JobKind::Triage, ids).await.map(|_| ()).map_err(err)
}

#[tauri::command]
pub async fn analyze_items(core: St<'_>, ids: Vec<ItemId>) -> Res<()> {
    jobs::enqueue(&core, JobKind::Analyze, ids).await.map(|_| ()).map_err(err)
}

/// Runs the unfinished items of a topic (or of everything): the triage or analysis that failed
/// again, and a triage for what was never scored. With `dry_run` it only says how many.
#[tauri::command]
pub async fn run_unfinished_items(
    core: St<'_>,
    topic_id: Option<TopicId>,
    dry_run: Option<bool>,
) -> Res<UnfinishedRun> {
    jobs::run_unfinished(&core, topic_id, dry_run.unwrap_or(false)).await.map_err(err)
}

#[tauri::command]
pub async fn open_document(app: AppHandle, core: St<'_>, id: ItemId) -> Res<String> {
    match item_ops::document(&core, id).await.map_err(err)? {
        DocTarget::File(p) => {
            let s = p.to_string_lossy().to_string();
            app.opener().open_path(s.clone(), None::<&str>).map_err(|e| format!("Cannot open the document: {e}"))?;
            Ok(s)
        }
        DocTarget::Url { url, .. } => {
            app.opener().open_url(url.clone(), None::<&str>).map_err(|e| format!("Cannot open the link: {e}"))?;
            Ok(url)
        }
    }
}

/// What opening the item's document comes to (downloading it first when needed): Scout's
/// reader for a PDF, the system's viewer for another file, the item's page when there is none.
#[tauri::command]
pub async fn reader_document(core: St<'_>, id: ItemId) -> Res<ReaderDoc> {
    item_ops::reader_document(&core, id).await.map_err(err)
}

/// Fetches the item's PDF through a window that loads its site like a browser, for a site that
/// gives the file to nothing else. Returns what opening the document then comes to.
#[tauri::command]
pub async fn fetch_document_in_window(app: AppHandle, core: St<'_>, id: ItemId) -> Res<ReaderDoc> {
    crate::fetch_window::fetch(&app, &core, id).await.map_err(err)?;
    item_ops::reader_document(&core, id).await.map_err(err)
}

/// The bytes of the item's PDF, for Scout's reader.
#[tauri::command]
pub async fn read_document(core: St<'_>, id: ItemId) -> Result<tauri::ipc::Response, String> {
    item_ops::document_bytes(&core, id).await.map(tauri::ipc::Response::new).map_err(err)
}

/// The reader's highlights and notes on an item, in reading order.
#[tauri::command]
pub async fn list_annotations(core: St<'_>, item_id: ItemId) -> Res<Vec<Annotation>> {
    core.db.call(move |c| annotations::list(c, item_id)).await.map_err(err)
}

/// The highlights and notes, on any item's document, that have the words of a search.
#[tauri::command]
pub async fn search_notes(core: St<'_>, query: String) -> Res<Vec<NoteHit>> {
    core.db.call(move |c| annotations::search(c, &query, 30)).await.map_err(err)
}

/// Adds a highlight or note (id 0), or changes the colour and comment of one.
#[tauri::command]
pub async fn save_annotation(core: St<'_>, annotation: Annotation) -> Res<Annotation> {
    core.db.call(move |c| annotations::save(c, annotation, crate::core::now())).await.map_err(err)
}

#[tauri::command]
pub async fn delete_annotation(core: St<'_>, id: i64) -> Res<()> {
    core.db.call(move |c| annotations::delete(c, id)).await.map(|_| ()).map_err(err)
}

/// Whether Scout can read scanned pages yet.
#[tauri::command]
pub async fn ocr_state(core: St<'_>) -> Res<OcrState> {
    Ok(ocr::state(&core))
}

/// Downloads the files the text recognition needs, once.
#[tauri::command]
pub async fn prepare_ocr(core: St<'_>) -> Res<OcrState> {
    ocr::prepare(&core).await.map_err(err)
}

/// What Scout read on the pages of an item's scan so far.
#[tauri::command]
pub async fn list_page_text(core: St<'_>, item_id: ItemId) -> Res<Vec<PageText>> {
    ocr::pages(&core, item_id).await.map_err(err)
}

/// Reads the text of one page from its image. The body is the image, a byte of grey for each
/// pixel; the headers say which page of which item it is, and its width and height.
#[tauri::command]
pub async fn recognize_page(core: St<'_>, request: tauri::ipc::Request<'_>) -> Res<PageText> {
    let tauri::ipc::InvokeBody::Raw(grey) = request.body() else {
        return Err("The page image is missing.".into());
    };
    let number = |name: &str| {
        let value = request.headers().get(name).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok());
        value.ok_or_else(|| "The page image is missing what it is of.".to_string())
    };
    let side = |name: &str| number(name).map(|v| u32::try_from(v).unwrap_or(0));
    let (item, page, width, height) = (number("x-item")?, side("x-page")?, side("x-width")?, side("x-height")?);
    ocr::recognize(&core, item, page, width, height, grey.clone()).await.map_err(err)
}

/// Shows the model a diagram it drew, as a picture of where it lies on the page (the body, a
/// PNG), to confirm or correct it. The headers say which diagram: the item, the answer and
/// the place of the diagram among what that answer does. Returns the action as it is now.
#[tauri::command]
pub async fn look_at_diagram(core: St<'_>, request: tauri::ipc::Request<'_>) -> Res<DocAction> {
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else {
        return Err("The picture is missing.".into());
    };
    let number = |name: &str| {
        let value = request.headers().get(name).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<i64>().ok());
        value.ok_or_else(|| "The picture is missing what it is of.".to_string())
    };
    let (item, chat, index) =
        (number("x-item")?, number("x-chat")?, usize::try_from(number("x-index")?).unwrap_or(usize::MAX));
    ask::look_at_diagram(&core, item, chat, index, png.clone()).await.map_err(err)
}

/// The conversation about an item, oldest first.
#[tauri::command]
pub async fn item_chat(core: St<'_>, item_id: ItemId) -> Res<Vec<ChatMessage>> {
    ask::history(&core, item_id).await.map_err(err)
}

/// Asks a question about an item; returns the conversation including the answer. `options`:
/// the passage it is about and, only when the reader chose them for this question, searches of
/// OpenAlex and web search.
#[tauri::command]
pub async fn ask_item(
    core: St<'_>,
    item_id: ItemId,
    question: String,
    options: Option<AskOptions>,
) -> Res<Vec<ChatMessage>> {
    ask::ask(&core, item_id, &question, options.unwrap_or_default()).await.map_err(err)
}

/// Proposes searches of OpenAlex for a question, for the reader to check before any is sent.
#[tauri::command]
pub async fn plan_lookup(
    core: St<'_>,
    item_id: ItemId,
    question: String,
    context: Option<AskContext>,
) -> Res<Vec<String>> {
    ask::plan_lookup(&core, item_id, &question, context).await.map_err(err)
}

#[tauri::command]
pub async fn clear_item_chat(core: St<'_>, item_id: ItemId) -> Res<()> {
    ask::clear(&core, item_id).await.map_err(err)
}

/// The latest digest briefing of a topic, unless dismissed.
#[tauri::command]
pub async fn topic_briefing(core: St<'_>, topic_id: TopicId) -> Res<Option<TopicBriefing>> {
    core.db.call(move |c| briefings::get(c, topic_id)).await.map_err(err)
}

#[tauri::command]
pub async fn dismiss_briefing(core: St<'_>, topic_id: TopicId) -> Res<()> {
    core.db.call(move |c| briefings::dismiss(c, topic_id)).await.map_err(err)
}

#[tauri::command]
pub async fn mark_all_read(core: St<'_>, topic_id: Option<TopicId>) -> Res<()> {
    core.db.call(move |c| items::mark_all_read(c, topic_id)).await.map_err(err)?;
    core.sink.items_changed(topic_id);
    Ok(())
}

#[tauri::command]
pub async fn export_items(core: St<'_>, ids: Vec<ItemId>, format: String, path: String) -> Res<String> {
    item_ops::export_items(&core, ids, &format, &path).await.map_err(err)
}

// ------------------------------------------------------------------ Zotero

/// Checks and stores the Zotero API key (empty removes it); returns the saved settings.
#[tauri::command]
pub async fn set_zotero_key(core: St<'_>, key: String) -> Res<Settings> {
    zotero::set_key(&core, key).await.map_err(err)
}

#[tauri::command]
pub async fn check_zotero(core: St<'_>) -> Res<ZoteroAccount> {
    zotero::check(&core).await.map_err(err)
}

#[tauri::command]
pub async fn zotero_collections(core: St<'_>) -> Res<Vec<ZoteroCollection>> {
    zotero::collections(&core).await.map_err(err)
}

#[tauri::command]
pub async fn send_to_zotero(core: St<'_>, ids: Vec<ItemId>, resend: bool) -> Res<ZoteroSendResult> {
    zotero::send(&core, ids, resend).await.map_err(err)
}

#[tauri::command]
pub async fn send_starred_to_zotero(core: St<'_>, topic_id: Option<TopicId>) -> Res<ZoteroSendResult> {
    zotero::send_starred(&core, topic_id).await.map_err(err)
}

// ------------------------------------------------------------------ scanning

#[tauri::command]
pub async fn scan_now(core: St<'_>, topic_id: Option<TopicId>) -> Res<()> {
    scheduler::scan_now(&core, topic_id).await.map_err(err)
}

#[tauri::command]
pub async fn stop_scan(core: St<'_>) -> Res<()> {
    scheduler::stop(&core);
    Ok(())
}

#[tauri::command]
pub async fn scan_status(core: St<'_>) -> Res<ScanStatus> {
    Ok(core.status.snapshot())
}

/// Pauses or resumes scheduled scans, as the tray menu does.
#[tauri::command]
pub async fn set_scans_paused(app: AppHandle, core: St<'_>, paused: bool) -> Res<()> {
    scheduler::set_paused(&core, paused).await.map_err(err)?;
    crate::tray::sync_pause(&app, paused);
    Ok(())
}

#[tauri::command]
pub async fn get_logs(core: St<'_>, limit: u32) -> Res<Vec<LogEntry>> {
    core.db.call(move |c| logs::recent(c, limit)).await.map_err(err)
}

#[tauri::command]
pub async fn clear_logs(core: St<'_>) -> Res<()> {
    core.db.call(|c| logs::clear(c)).await.map_err(err)
}

// ------------------------------------------------------------------ AI providers

#[tauri::command]
pub async fn list_providers(core: St<'_>) -> Res<Vec<ProviderConfig>> {
    providers::list(&core).await.map_err(err)
}

#[tauri::command]
pub async fn provider_presets() -> Res<Vec<ProviderConfig>> {
    Ok(ai::default_providers())
}

#[tauri::command]
pub async fn set_active_provider(core: St<'_>, id: String) -> Res<()> {
    providers::set_active(&core, &id).await.map_err(err)
}

#[tauri::command]
pub async fn save_provider(core: St<'_>, provider: ProviderConfig, api_key: Option<String>) -> Res<ProviderConfig> {
    providers::save(&core, provider, api_key).await.map_err(err)
}

#[tauri::command]
pub async fn delete_provider(core: St<'_>, id: String) -> Res<()> {
    providers::delete(&core, &id).await.map_err(err)
}

#[tauri::command]
pub async fn test_provider(core: St<'_>, id: String) -> Res<String> {
    let client = providers::client_for(&core, &id).await.map_err(err)?;
    let fut = ai::test(&client);
    match tokio::time::timeout(std::time::Duration::from_secs(90), fut).await {
        Ok(r) => r.map_err(err),
        Err(_) => Err("The provider did not answer within 90 s.".into()),
    }
}

#[tauri::command]
pub async fn list_models(core: St<'_>, id: String) -> Res<Vec<String>> {
    let id2 = id.clone();
    let config = core
        .db
        .call(move |c| config::get_provider(c, &id2))
        .await
        .map_err(err)?
        .ok_or_else(|| "AI provider not found.".to_string())?;
    // Listing models may work without a key (e.g. Ollama); try anyway.
    let client = match providers::client_for(&core, &id).await {
        Ok(c) => c,
        Err(_) => ai::AiClient { config, api_key: None, http: core.http.clone() },
    };
    match tokio::time::timeout(std::time::Duration::from_secs(30), ai::list_models(&client)).await {
        Ok(r) => r.map_err(err),
        Err(_) => Err("The provider did not answer within 30 s.".into()),
    }
}

// ------------------------------------------------------------------ notification channels

#[tauri::command]
pub async fn list_channel_kinds() -> Res<Vec<ChannelInfo>> {
    Ok(notify::registry())
}

#[tauri::command]
pub async fn list_channels(core: St<'_>) -> Res<Vec<Channel>> {
    channel_ops::list(&core).await.map_err(err)
}

#[tauri::command]
pub async fn save_channel(core: St<'_>, channel: Channel, secrets: HashMap<String, String>) -> Res<Channel> {
    channel_ops::save(&core, channel, secrets).await.map_err(err)
}

#[tauri::command]
pub async fn delete_channel(core: St<'_>, id: String) -> Res<()> {
    channel_ops::delete(&core, &id).await.map_err(err)
}

#[tauri::command]
pub async fn test_channel(core: St<'_>, id: String) -> Res<()> {
    crate::core::dispatch::test_channel(&core, &id).await.map_err(err)
}

// ------------------------------------------------------------------ settings & misc

#[tauri::command]
pub async fn get_settings(core: St<'_>) -> Res<Settings> {
    Ok(core.settings())
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, core: St<'_>, settings: Settings) -> Res<Settings> {
    let saved = core.save_settings(settings).map_err(err)?;
    sync_autostart(&app, &core, saved.start_with_os);
    Ok(saved)
}

/// Makes the OS login item match the setting. Failures are logged, not fatal.
pub fn sync_autostart(app: &AppHandle, core: &Core, want: bool) {
    let al = app.autolaunch();
    let is = al.is_enabled().unwrap_or(!want);
    if is == want {
        return;
    }
    let res = if want { al.enable() } else { al.disable() };
    if let Err(e) = res {
        core.warn(None, format!("Cannot change \"start with the system\": {e}"));
    }
}

#[tauri::command]
pub async fn usage_summary(core: St<'_>, days: u32) -> Res<UsageSummary> {
    item_ops::usage_summary(&core, days).await.map_err(err)
}

#[tauri::command]
pub async fn check_updates(core: St<'_>) -> Res<UpdateInfo> {
    updates::check(&core.http, core.settings().beta_updates).await.map_err(err)
}

/// Readies the update `check_updates` reports for the signed updater, from that
/// release's own manifest so beta versions install too. Returns what the
/// updater's JS `Update` is built from, or None when nothing newer is signed.
#[tauri::command]
pub async fn prepare_update(webview: tauri::Webview, core: St<'_>) -> Res<Option<Value>> {
    use tauri::Manager as _;
    use tauri_plugin_updater::UpdaterExt as _;
    let Some(release) = updates::latest_release(&core.http, core.settings().beta_updates).await.map_err(err)? else {
        return Ok(None);
    };
    let manifest = release.manifest_url().parse().map_err(|e| format!("Bad update address: {e}"))?;
    let updater =
        webview.updater_builder().endpoints(vec![manifest]).and_then(|b| b.build()).map_err(|e| e.to_string())?;
    let Some(update) = updater.check().await.map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let mut meta = serde_json::json!({
        "currentVersion": update.current_version.clone(),
        "version": update.version.clone(),
        "body": update.body.clone(),
        "rawJson": update.raw_json.clone(),
    });
    meta["rid"] = webview.resources_table().add(update).into();
    Ok(Some(meta))
}

/// Writes everything Scout keeps (without API keys) to one zip file.
#[tauri::command]
pub async fn create_backup(core: St<'_>, path: String, with_documents: bool) -> Res<BackupInfo> {
    backup::create(&core, path.into(), with_documents).await.map_err(err)
}

/// What a backup file holds.
#[tauri::command]
pub async fn inspect_backup(path: String) -> Res<BackupInfo> {
    let path = std::path::PathBuf::from(path);
    tokio::task::spawn_blocking(move || backup::inspect(&path)).await.map_err(|e| e.to_string())?.map_err(err)
}

/// Readies a backup to replace the current data. It takes effect when Scout restarts.
#[tauri::command]
pub async fn restore_backup(core: St<'_>, path: String) -> Res<BackupInfo> {
    // Nothing should be half-written when the restart comes.
    scheduler::stop(&core);
    backup::prepare_restore(&core, path.into()).await.map_err(err)
}

#[tauri::command]
pub async fn data_dir(core: St<'_>) -> Res<String> {
    Ok(core.paths.data.to_string_lossy().to_string())
}

#[tauri::command]
pub async fn app_version() -> Res<String> {
    Ok(env!("CARGO_PKG_VERSION").to_string())
}
