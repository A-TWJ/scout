//! System tray icon and menu.

use std::sync::Arc;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::core::{scheduler, Core};

fn pause_label(paused: bool) -> &'static str {
    if paused {
        "Resume scheduled scans"
    } else {
        "Pause scheduled scans"
    }
}

/// The tray's pause entry, kept so the window can change its text too.
struct PauseItem(MenuItem<Wry>);

/// Makes the tray menu say what pausing from the window did.
pub fn sync_pause(app: &AppHandle, paused: bool) {
    if let Some(item) = app.try_state::<PauseItem>() {
        let _ = item.0.set_text(pause_label(paused));
    }
}

/// Shows, restores and focuses the main window.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn build(app: &AppHandle, core: Arc<Core>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Scout", true, None::<&str>)?;
    let scan = MenuItem::with_id(app, "scan", "Scan all now", true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", pause_label(core.scheduler.is_paused()), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Scout", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &scan, &pause, &sep, &quit])?;
    app.manage(PauseItem(pause.clone()));

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Scout")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "scan" => {
                let core = core.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = scheduler::scan_now(&core, None).await {
                        core.warn(None, format!("{e:#}"));
                    }
                });
            }
            "pause" => {
                let core = core.clone();
                let pause = pause.clone();
                tauri::async_runtime::spawn(async move {
                    let paused = !core.scheduler.is_paused();
                    match scheduler::set_paused(&core, paused).await {
                        Ok(()) => {
                            let _ = pause.set_text(pause_label(paused));
                        }
                        Err(e) => core.error(None, format!("{e:#}")),
                    }
                });
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}
