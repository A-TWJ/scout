pub mod ai;
mod commands;
pub mod core;
pub mod events;
mod fetch_window;
pub mod models;
pub mod notify;
pub mod sources;
mod tray;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_window_state::StateFlags;

use crate::core::paths::Paths;
use crate::core::{scheduler, Core};
use crate::events::{EventSink, Sink};
use crate::models::{GraphScores, ItemId, LogEntry, ScanStatus, TopicId};

pub const EVT_LOG: &str = "scout://log";
pub const EVT_ITEMS_CHANGED: &str = "scout://items-changed";
pub const EVT_SCAN_STATUS: &str = "scout://scan-status";
pub const EVT_BUSY_ITEMS: &str = "scout://busy-items";
pub const EVT_NAVIGATE: &str = "scout://navigate";
pub const EVT_GRAPH_SCORES: &str = "scout://graph-scores";

/// Forwards core events to the webview and shows native notifications.
struct TauriSink {
    app: AppHandle,
}

impl EventSink for TauriSink {
    fn log(&self, entry: LogEntry) {
        let _ = self.app.emit(EVT_LOG, entry);
    }

    fn items_changed(&self, topic_id: Option<TopicId>) {
        let _ = self.app.emit(EVT_ITEMS_CHANGED, serde_json::json!({ "topicId": topic_id }));
    }

    fn scan_status(&self, status: &ScanStatus) {
        let _ = self.app.emit(EVT_SCAN_STATUS, status);
    }

    fn busy_items(&self, ids: &[ItemId]) {
        let _ = self.app.emit(EVT_BUSY_ITEMS, ids);
    }

    fn graph_scores(&self, scores: &GraphScores) {
        let _ = self.app.emit(EVT_GRAPH_SCORES, scores);
    }

    fn desktop_notify(&self, title: &str, body: &str) {
        if let Err(e) = self.app.notification().builder().title(title).body(body).show() {
            eprintln!("desktop notification failed: {e}");
        }
    }
}

fn startup_failed(app: &AppHandle, err: &anyhow::Error) {
    let handle = app.clone();
    app.dialog()
        .message(format!("Scout could not start.\n\n{err:#}"))
        .title("Scout")
        .kind(MessageDialogKind::Error)
        .show(move |_| handle.exit(1));
}

/// Starts the desktop app. `minimized`: start hidden in the tray (autostart passes `--minimized`).
pub fn run(minimized: bool) {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| tray::show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::all() & !StateFlags::VISIBLE)
                .build(),
        )
        .setup(move |app| {
            let handle = app.handle().clone();
            let sink: Sink = Arc::new(TauriSink { app: handle.clone() });
            let core = match Paths::resolve().and_then(|p| Core::open(p, sink)) {
                Ok(c) => c,
                Err(e) => {
                    startup_failed(&handle, &e);
                    return Ok(());
                }
            };
            app.manage(core.clone());
            tray::build(&handle, core.clone())?;

            let settings = core.settings();
            if !(minimized || settings.start_minimized) {
                tray::show_main(&handle);
            }
            if settings.start_with_os {
                commands::sync_autostart(&handle, &core, true);
            }
            core.info(None, format!("Scout {} started.", env!("CARGO_PKG_VERSION")));
            tauri::async_runtime::spawn(async move {
                scheduler::start(&core);
                scheduler::refresh_next(&core).await;
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            // Scout's own window goes to the tray; a window that fetches a document just closes.
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let to_tray = window
                    .app_handle()
                    .try_state::<Arc<Core>>()
                    .map(|c| c.settings().minimize_to_tray)
                    .unwrap_or(false);
                if to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_topics,
            commands::get_library,
            commands::save_library,
            commands::get_topic,
            commands::save_topic,
            commands::delete_topic,
            commands::new_topic_template,
            commands::generate_topic,
            commands::generate_topic_from_paper,
            commands::suggest_topic_changes,
            commands::topic_stats,
            commands::export_topic,
            commands::import_topic,
            commands::export_topic_file,
            commands::import_topic_file,
            commands::duplicate_topic,
            commands::test_topic,
            commands::test_topic_triage,
            commands::list_source_kinds,
            commands::preview_source,
            commands::source_keys_stored,
            commands::set_source_key,
            commands::follow_targets,
            commands::resolve_paper,
            commands::search_authors,
            commands::follow_source,
            commands::search_papers,
            commands::add_paper,
            commands::read_local_paper,
            commands::citation_graph,
            commands::expand_graph,
            commands::score_graph,
            commands::stop_graph_scores,
            commands::list_items,
            commands::get_item,
            commands::set_items_status,
            commands::set_starred,
            commands::set_feedback,
            commands::delete_items,
            commands::triage_items,
            commands::analyze_items,
            commands::run_unfinished_items,
            commands::move_items,
            commands::attach_document,
            commands::open_document,
            commands::reader_document,
            commands::read_document,
            commands::list_annotations,
            commands::search_notes,
            commands::look_at_diagram,
            commands::save_annotation,
            commands::delete_annotation,
            commands::fetch_document_in_window,
            commands::ocr_state,
            commands::prepare_ocr,
            commands::list_page_text,
            commands::recognize_page,
            commands::plan_lookup,
            commands::item_chat,
            commands::ask_item,
            commands::clear_item_chat,
            commands::topic_briefing,
            commands::dismiss_briefing,
            commands::mark_all_read,
            commands::export_items,
            commands::set_zotero_key,
            commands::check_zotero,
            commands::zotero_collections,
            commands::send_to_zotero,
            commands::send_starred_to_zotero,
            commands::scan_now,
            commands::stop_scan,
            commands::scan_status,
            commands::set_scans_paused,
            commands::get_logs,
            commands::clear_logs,
            commands::list_providers,
            commands::provider_presets,
            commands::set_active_provider,
            commands::save_provider,
            commands::delete_provider,
            commands::test_provider,
            commands::list_models,
            commands::list_channel_kinds,
            commands::list_channels,
            commands::save_channel,
            commands::delete_channel,
            commands::test_channel,
            commands::get_settings,
            commands::save_settings,
            commands::usage_summary,
            commands::check_updates,
            commands::prepare_update,
            commands::create_backup,
            commands::inspect_backup,
            commands::restore_backup,
            commands::data_dir,
            commands::app_version,
        ])
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|_, _| {}),
        Err(e) => {
            eprintln!("Scout failed to start: {e}");
            std::process::exit(1);
        }
    }
}

fn cli_runtime() -> Option<tokio::runtime::Runtime> {
    match tokio::runtime::Runtime::new() {
        Ok(rt) => Some(rt),
        Err(e) => {
            eprintln!("cannot start the async runtime: {e}");
            None
        }
    }
}

/// `scout scan [--topic <id>]`: scans headlessly, prints progress, returns the exit code.
pub fn cli_scan(topic: Option<TopicId>) -> i32 {
    let Some(rt) = cli_runtime() else { return 1 };
    match rt.block_on(crate::core::console::scan(topic)) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    }
}

/// `scout backup <file>`: writes a backup, returns the exit code.
pub fn cli_backup(file: std::path::PathBuf, with_documents: bool) -> i32 {
    let Some(rt) = cli_runtime() else { return 1 };
    match rt.block_on(crate::core::console::backup(file, with_documents)) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    }
}

/// `scout topics`: lists topics, returns the exit code.
pub fn cli_topics() -> i32 {
    match crate::core::console::list_topics() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("error: {e:#}");
            1
        }
    }
}
