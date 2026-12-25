// Tray-first lifecycle
// =====================
// This app lives in the menubar/tray, not in its window:
//
//   - Closing the window HIDES it (see `on_window_event` below). The process
//     keeps running.
//   - The tray menu is the only way to fully quit: "Quit" calls `app.exit(0)`.
//   - "Open" re-shows and focuses the hidden window.
//   - As a safety net, `RunEvent::ExitRequested` without an exit code (e.g. the
//     last window being destroyed) is vetoed so the process never dies silently;
//     an explicit `app.exit(..)` from the tray passes through.

pub mod app_core;

use std::sync::Arc;

use serde::Serialize;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, Manager, State,
};
use tauri_plugin_autostart::ManagerExt;

use app_core::{Core, EventSink, Mailbox, Message, MessageSummary, ServerState, DEFAULT_PORT};

const MESSAGE_STORED_EVENT: &str = "message-stored";
const SERVER_STATE_EVENT: &str = "server-state-changed";

/// Forwards core events to the window.
struct WindowEvents(tauri::AppHandle);

impl WindowEvents {
    fn emit(&self, event: &str, payload: impl Serialize + Clone) {
        if let Err(error) = self.0.emit(event, payload) {
            eprintln!("could not send {event} to the window: {error}");
        }
    }
}

impl EventSink for WindowEvents {
    fn message_stored(&self, message: &MessageSummary) {
        self.emit(MESSAGE_STORED_EVENT, message);
    }

    fn server_state_changed(&self, state: &ServerState) {
        self.emit(SERVER_STATE_EVENT, state);
    }
}

#[tauri::command]
fn list_mailboxes(core: State<Core>) -> Result<Vec<Mailbox>, String> {
    core.list_mailboxes().map_err(|e| e.to_string())
}

#[tauri::command]
fn list_messages(
    core: State<Core>,
    mailbox_id: Option<i64>,
) -> Result<Vec<MessageSummary>, String> {
    core.list_messages(mailbox_id).map_err(|e| e.to_string())
}

/// Runs off the main thread, because parsing a large message takes time.
#[tauri::command(async)]
fn open_message(core: State<Core>, id: i64) -> Result<Option<Message>, String> {
    core.open_message(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_server_state(core: State<Core>) -> ServerState {
    core.server_state()
}

/// App settings exposed to the frontend. The OS login item is the only copy of
/// `autostart_enabled`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
pub struct Settings {
    pub autostart_enabled: bool,
}

#[tauri::command]
fn get_settings(app: tauri::AppHandle) -> Result<Settings, String> {
    let autostart_enabled = app.autolaunch().is_enabled().map_err(|e| e.to_string())?;
    Ok(Settings { autostart_enabled })
}

#[tauri::command]
fn update_settings(app: tauri::AppHandle, settings: Settings) -> Result<Settings, String> {
    let autolaunch = app.autolaunch();
    let currently_enabled = autolaunch.is_enabled().map_err(|e| e.to_string())?;
    if settings.autostart_enabled != currently_enabled {
        if settings.autostart_enabled {
            autolaunch.enable().map_err(|e| e.to_string())?;
        } else {
            autolaunch.disable().map_err(|e| e.to_string())?;
        }
    }
    get_settings(app)
}

/// Also retries a port that was taken, when given the same one.
#[tauri::command]
async fn change_port(core: State<'_, Core>, port: u16) -> Result<ServerState, String> {
    core.change_port(port).await.map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            list_mailboxes,
            list_messages,
            open_message,
            get_server_state,
            change_port
        ])
        .setup(|app| {
            let core = tauri::async_runtime::block_on(Core::start(
                &app.path().app_data_dir()?,
                DEFAULT_PORT,
                Arc::new(WindowEvents(app.handle().clone())),
            ))?;
            app.manage(core);

            let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &quit])?;

            TrayIconBuilder::with_id("main-tray")
                // A template icon is drawn in one color to match the menubar theme.
                .icon_templated(app.default_window_icon().expect("bundled icon").clone())
                .menu(&menu)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => {
                        if let Some(window) = app.get_webview_window("main") {
                            let _ = window.show();
                            let _ = window.unminimize();
                            let _ = window.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Close button → hide, keep running (tray-first; see module comment).
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            if let tauri::RunEvent::ExitRequested { code, api, .. } = event {
                // Veto implicit exits (no code = not from `app.exit`); the tray
                // menu's Quit passes an explicit code and is allowed through.
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
