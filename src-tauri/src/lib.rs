// Tray-first lifecycle
// =====================
// This app lives in the menubar/tray, not in its window:
//
//   - Closing the main window HIDES it (see `on_window_event` below). The process
//     keeps running.
//   - The tray menu is the only way to fully quit: "Quit" calls `app.exit(0)`.
//   - "Open" re-shows and focuses the hidden window.
//   - As a safety net, `RunEvent::ExitRequested` without an exit code (e.g. the
//     last window being destroyed) is vetoed so the process never dies silently;
//     an explicit `app.exit(..)` from the tray passes through.

pub mod app_core;
mod dialogs;
mod notifications;
mod preview;
mod windows;

use std::sync::Arc;

use serde::Serialize;
use tauri::{
    ipc::Response,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, State, WebviewWindow, WindowEvent, Wry,
};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::mpsc::UnboundedSender;

use app_core::{
    Core, EventSink, Mailbox, Message, MessageSummary, ServerState, Settings, DEFAULT_PORT,
};

const MESSAGE_STORED_EVENT: &str = "message-stored";
const MESSAGES_CHANGED_EVENT: &str = "messages-changed";
const SERVER_STATE_EVENT: &str = "server-state-changed";
const SETTINGS_EVENT: &str = "settings-changed";

const SETTINGS_MENU_ID: &str = "settings";

/// Forwards core events to the windows, and new mail to the notifications.
struct AppEvents {
    app: AppHandle,
    arrivals: UnboundedSender<MessageSummary>,
}

impl AppEvents {
    fn emit(&self, event: &str, payload: impl Serialize + Clone) {
        if let Err(error) = self.app.emit(event, payload) {
            eprintln!("could not send {event} to the window: {error}");
        }
    }
}

impl EventSink for AppEvents {
    fn message_stored(&self, message: &MessageSummary) {
        self.emit(MESSAGE_STORED_EVENT, message);
        // Fails only while the app quits.
        let _ = self.arrivals.send(message.clone());
    }

    fn messages_changed(&self) {
        self.emit(MESSAGES_CHANGED_EVENT, &());
    }

    fn server_state_changed(&self, state: &ServerState) {
        self.emit(SERVER_STATE_EVENT, state);
    }

    fn settings_changed(&self, settings: &Settings) {
        self.emit(SETTINGS_EVENT, settings);
    }
}

#[tauri::command]
fn list_mailboxes(core: State<Core>) -> Result<Vec<Mailbox>, String> {
    core.list_mailboxes().map_err(|e| e.to_string())
}

/// Blank `search` lists every message.
#[tauri::command]
fn list_messages(
    core: State<Core>,
    mailbox_id: Option<i64>,
    search: &str,
) -> Result<Vec<MessageSummary>, String> {
    core.search(mailbox_id, search).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_message(core: State<Core>, id: i64) -> Result<Option<Message>, String> {
    core.open_message(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_server_state(core: State<Core>) -> ServerState {
    core.server_state()
}

#[tauri::command]
fn mark_read(core: State<Core>, id: i64) -> Result<(), String> {
    core.mark_read(id).map_err(|e| e.to_string())
}

#[tauri::command]
fn mark_all_read(core: State<Core>, mailbox_id: Option<i64>) -> Result<(), String> {
    core.mark_all_read(mailbox_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_muted(core: State<Core>, mailbox_id: i64, muted: bool) -> Result<(), String> {
    core.set_muted(mailbox_id, muted).map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_message(core: State<Core>, id: i64) -> Result<(), String> {
    core.delete_message(id).map_err(|e| e.to_string())
}

/// Does nothing if the user cancels.
#[tauri::command]
async fn clear_mailbox(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: i64,
) -> Result<(), String> {
    let (name, messages) = describe_mailbox(&core, id)?;
    let question = format!("Delete all messages in \"{name}\"?");
    let detail = format!("This deletes {messages}. The mailbox stays.");
    if dialogs::confirm_deletion(&window, &question, &detail, "Delete Messages") {
        core.clear_mailbox(id).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Does nothing if the user cancels.
#[tauri::command]
async fn delete_mailbox(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: i64,
) -> Result<(), String> {
    let (name, messages) = describe_mailbox(&core, id)?;
    let question = format!("Delete the mailbox \"{name}\"?");
    let detail =
        format!("This deletes {messages}. The mailbox returns when its project sends mail again.");
    if dialogs::confirm_deletion(&window, &question, &detail, "Delete Mailbox") {
        core.delete_mailbox(id).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A mailbox's name, and its message count in words.
fn describe_mailbox(core: &Core, id: i64) -> Result<(String, String), String> {
    let mailboxes = core.list_mailboxes().map_err(|e| e.to_string())?;
    let mailbox = mailboxes.into_iter().find(|mailbox| mailbox.id == id);
    let name = mailbox.ok_or("This mailbox no longer exists.")?.name;
    let messages = core.list_messages(Some(id)).map_err(|e| e.to_string())?;
    Ok((name, dialogs::count_messages(messages.len() as u32)))
}

/// Sends plain bytes, because a large message is slow to send as JSON.
#[tauri::command(async)]
fn get_raw_source(core: State<Core>, id: i64) -> Result<Response, String> {
    let raw = core.raw_source(id).map_err(|e| e.to_string())?;
    Ok(Response::new(raw.unwrap_or_default()))
}

/// Also retries a port that was taken, when given the same one.
#[tauri::command]
async fn change_port(core: State<'_, Core>, port: u16) -> Result<ServerState, String> {
    core.change_port(port).await.map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(core: State<Core>) -> Result<Settings, String> {
    core.settings().map_err(|e| e.to_string())
}

/// Asks first when a lower message limit deletes mail, and changes nothing if
/// the user cancels.
#[tauri::command]
async fn update_settings(
    window: WebviewWindow,
    core: State<'_, Core>,
    settings: Settings,
) -> Result<(), String> {
    let limit = settings.message_limit;
    let deleted = core.count_over_limit(limit).map_err(|e| e.to_string())?;
    if limit > 0 && deleted > 0 {
        let kept = dialogs::count_messages(limit);
        let question = format!("Keep only {kept} in each mailbox?");
        let detail = format!(
            "This deletes the oldest mail: {} in total.",
            dialogs::count_messages(deleted)
        );
        if !dialogs::confirm_deletion(&window, &question, &detail, "Delete Messages") {
            return Ok(());
        }
    }
    core.update_settings(&settings).map_err(|e| e.to_string())
}

/// macOS keeps the login item, so its state is always read from there.
#[tauri::command]
fn get_launch_at_login(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_launch_at_login(app: AppHandle, enabled: bool) -> Result<bool, String> {
    if enabled != get_launch_at_login(app.clone())? {
        let autolaunch = app.autolaunch();
        let result = if enabled {
            autolaunch.enable()
        } else {
            autolaunch.disable()
        };
        result.map_err(|e| e.to_string())?;
    }
    get_launch_at_login(app)
}

#[tauri::command]
async fn open_settings(app: AppHandle) -> Result<(), String> {
    windows::show_settings(&app).map_err(|e| e.to_string())
}

/// The standard Mac menu with Settings added to the app's own submenu.
fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    let settings = MenuItem::with_id(app, SETTINGS_MENU_ID, "Settings…", true, Some("Cmd+,"))?;
    if let Some(app_submenu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        // Below "About Mailwerk" and its separator.
        app_submenu.insert_items(&[&settings, &PredefinedMenuItem::separator(app)?], 2)?;
    }
    Ok(menu)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(preview::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            get_settings,
            update_settings,
            get_launch_at_login,
            set_launch_at_login,
            open_settings,
            list_mailboxes,
            list_messages,
            open_message,
            get_raw_source,
            mark_read,
            mark_all_read,
            set_muted,
            delete_message,
            clear_mailbox,
            delete_mailbox,
            get_server_state,
            change_port
        ])
        .menu(app_menu)
        .on_menu_event(|app, event| {
            if event.id == SETTINGS_MENU_ID {
                if let Err(error) = windows::show_settings(app) {
                    eprintln!("could not open Settings: {error}");
                }
            }
        })
        .setup(|app| {
            let events = AppEvents {
                app: app.handle().clone(),
                arrivals: notifications::start(app.handle())?,
            };
            let core = tauri::async_runtime::block_on(Core::start(
                &app.path().app_data_dir()?,
                DEFAULT_PORT,
                Arc::new(events),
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
                    "open" => windows::show_main(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            Ok(())
        })
        .on_window_event(|window, event| {
            // Tray-first: closing the main window hides it. See the top comment.
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == windows::MAIN {
                    let _ = window.hide();
                    api.prevent_close();
                }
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
