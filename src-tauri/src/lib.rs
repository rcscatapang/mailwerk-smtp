// Tray-first lifecycle
// =====================
// This app lives in the macOS menubar or the Windows tray, not in its window:
//
//   - Closing the main window HIDES it, or removes it if the user chose to free
//     its memory (see `windows.rs`). The process keeps running.
//   - "Quit" in the tray menu, and in the app menu of macOS (Cmd+Q) or "Exit" in
//     the File menu of Windows, ends the process, and mail is no longer caught.
//   - "Open" shows and focuses the window, and creates it if there is none.
//   - The Dock icon of macOS shows only while the window is open.
//   - The login item starts the app with no window.
//   - As a safety net, `RunEvent::ExitRequested` without an exit code (e.g. the
//     last window being destroyed) is vetoed so the process never dies silently;
//     an explicit `app.exit(..)` from the tray passes through.

pub mod app_core;
mod dialogs;
mod frame;
mod menu;
mod notifications;
mod page;
mod preview;
mod tray;
#[cfg(windows)]
mod webview2;
mod windows;

use std::{env, error::Error, path::Path, sync::Arc};

use serde::Serialize;
use tauri::{
    ipc::Response, AppHandle, Emitter, Manager, RunEvent, State, Theme, WebviewWindow, WindowEvent,
};
use tauri_plugin_autostart::ManagerExt;
use tokio::sync::mpsc::UnboundedSender;

use app_core::{
    AgentAccess, Appearance, CheckedLink, Core, CoreError, EventSink, FailedSend, Mailbox, Message,
    MessageSummary, ServerState, Settings, DEFAULT_AGENT_PORT, DEFAULT_PORT,
};

const MESSAGE_STORED_EVENT: &str = "message-stored";
const MESSAGES_CHANGED_EVENT: &str = "messages-changed";
const SERVER_STATE_EVENT: &str = "server-state-changed";
const FAILED_SENDS_EVENT: &str = "failed-sends-changed";
const SETTINGS_EVENT: &str = "settings-changed";

const MESSAGE_GONE: &str = "This message was deleted.";

const HIDDEN_ARG: &str = "--hidden";

/// Forwards core events to the window, the tray icon, and the notifications.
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
        tray::refresh(&self.app);
        // Fails only while the app quits.
        let _ = self.arrivals.send(message.clone());
    }

    fn messages_changed(&self) {
        self.emit(MESSAGES_CHANGED_EVENT, &());
        tray::refresh(&self.app);
    }

    fn server_state_changed(&self, state: &ServerState) {
        self.emit(SERVER_STATE_EVENT, state);
        tray::refresh(&self.app);
    }

    fn failed_sends_changed(&self) {
        self.emit(FAILED_SENDS_EVENT, &());
    }

    fn settings_changed(&self, settings: &Settings) {
        self.emit(SETTINGS_EVENT, settings);
        apply_appearance(&self.app, settings.appearance);
        windows::set_free_memory_on_close(&self.app, settings.free_memory_on_close);
    }
}

/// Themes the title bar and dialogs, and what `prefers-color-scheme` matches in
/// the UI.
fn apply_appearance(app: &AppHandle, appearance: Appearance) {
    app.set_theme(theme(appearance));
}

fn theme(appearance: Appearance) -> Option<Theme> {
    match appearance {
        Appearance::System => None,
        Appearance::Light => Some(Theme::Light),
        Appearance::Dark => Some(Theme::Dark),
    }
}

// Commands that use the database are `async`, which runs them off the main
// thread. A long search would otherwise freeze the window.

#[tauri::command(async)]
fn list_mailboxes(core: State<Core>) -> Result<Vec<Mailbox>, String> {
    core.list_mailboxes().map_err(|e| e.to_string())
}

/// Blank `search` lists every message.
#[tauri::command(async)]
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

/// Newest first. Empty after a restart.
#[tauri::command]
fn list_failed_sends(core: State<Core>) -> Vec<FailedSend> {
    core.failed_sends()
}

#[tauri::command]
fn clear_failed_sends(core: State<Core>) {
    core.clear_failed_sends();
}

#[tauri::command(async)]
fn set_read(core: State<Core>, id: i64, read: bool) -> Result<(), String> {
    core.set_read(id, read).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn mark_all_read(core: State<Core>, mailbox_id: Option<i64>) -> Result<(), String> {
    core.mark_all_read(mailbox_id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn set_muted(core: State<Core>, mailbox_id: i64, muted: bool) -> Result<(), String> {
    core.set_muted(mailbox_id, muted).map_err(|e| e.to_string())
}

#[tauri::command(async)]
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

#[tauri::command]
async fn check_links(core: State<'_, Core>, id: i64) -> Result<Vec<CheckedLink>, String> {
    core.check_links(id).await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn save_message(
    window: WebviewWindow,
    core: State<'_, Core>,
    id: i64,
) -> Result<bool, String> {
    let file = core.message_file(id).map_err(|e| e.to_string())?;
    dialogs::save(&window, &file.ok_or(MESSAGE_GONE)?)
}

#[tauri::command]
async fn save_attachment(
    window: WebviewWindow,
    core: State<'_, Core>,
    message_id: i64,
    part: u32,
) -> Result<bool, String> {
    let file = core
        .attachment(message_id, part)
        .map_err(|e| e.to_string())?;
    dialogs::save(&window, &file.ok_or(MESSAGE_GONE)?)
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

/// `None` while agent access is off.
#[tauri::command]
fn get_agent_access(core: State<Core>) -> Option<AgentAccess> {
    core.agent_access()
}

/// Also retries a port that was taken, when it is already on.
#[tauri::command]
async fn set_agent_access(
    core: State<'_, Core>,
    enabled: bool,
) -> Result<Option<AgentAccess>, String> {
    let access = core.set_agent_access(enabled).await;
    access.map_err(|e| e.to_string())
}

#[tauri::command]
async fn move_agent_port(core: State<'_, Core>) -> Result<Option<AgentAccess>, String> {
    core.move_agent_port().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn replace_agent_token(core: State<'_, Core>) -> Result<Option<AgentAccess>, String> {
    core.replace_agent_token().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn send_test_email(core: State<'_, Core>) -> Result<(), String> {
    core.send_test_email().await.map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn get_settings(core: State<Core>) -> Result<Settings, String> {
    core.settings().map_err(|e| e.to_string())
}

/// Asks first when a lower message limit deletes mail. Changes nothing and
/// returns `false` if the user cancels.
#[tauri::command]
async fn update_settings(
    window: WebviewWindow,
    core: State<'_, Core>,
    settings: Settings,
) -> Result<bool, String> {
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
            return Ok(false);
        }
    }
    core.update_settings(&settings).map_err(|e| e.to_string())?;
    Ok(true)
}

/// The system keeps the login item, so its state is always read from there.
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

/// The login item holds the path of the copy that created it. This points it at
/// this copy, for an app that was moved or installed again. A dev build leaves
/// it alone.
fn update_login_item(app: &AppHandle) -> Result<(), Box<dyn Error>> {
    let autolaunch = app.autolaunch();
    if tauri::is_dev() || !autolaunch.is_enabled()? {
        return Ok(());
    }
    if needs_new_login_item(app)? {
        autolaunch.enable()?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn needs_new_login_item(app: &AppHandle) -> Result<bool, Box<dyn Error>> {
    let file = format!("Library/LaunchAgents/{}.plist", app.package_info().name);
    let login_item = std::fs::read_to_string(app.path().home_dir()?.join(file))?;
    let this_copy = env::current_exe()?.canonicalize()?;
    Ok(!login_item.contains(&format!("<string>{}</string>", this_copy.display())))
}

/// macOS shows a message for each new login item. Windows shows none, so this
/// does not compare the paths.
#[cfg(windows)]
fn needs_new_login_item(_: &AppHandle) -> Result<bool, Box<dyn Error>> {
    Ok(true)
}

fn start_core(data_dir: &Path, events: AppEvents) -> Result<(Core, Settings), CoreError> {
    let core = tauri::async_runtime::block_on(Core::start(
        data_dir,
        DEFAULT_PORT,
        DEFAULT_AGENT_PORT,
        Arc::new(events),
    ))?;
    let settings = core.settings()?;
    Ok((core, settings))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Before the other plugins, so that a second copy starts none of them.
    #[cfg(windows)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(on_second_copy));
    #[cfg_attr(windows, allow(unused_mut))]
    let mut app = builder
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .arg(HIDDEN_ARG)
                .build(),
        )
        .plugin(preview::plugin())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            send_test_email,
            page::deliver_waiting_event,
            get_settings,
            update_settings,
            get_launch_at_login,
            set_launch_at_login,
            list_mailboxes,
            list_messages,
            open_message,
            get_raw_source,
            set_read,
            mark_all_read,
            check_links,
            save_message,
            save_attachment,
            set_muted,
            delete_message,
            clear_mailbox,
            delete_mailbox,
            get_server_state,
            list_failed_sends,
            clear_failed_sends,
            change_port,
            get_agent_access,
            set_agent_access,
            move_agent_port,
            replace_agent_token
        ])
        .manage(windows::MainWindow::default())
        .manage(page::Page::default())
        .menu(menu::create)
        .on_menu_event(menu::on_event)
        .setup(|app| {
            let events = AppEvents {
                app: app.handle().clone(),
                arrivals: notifications::start(app.handle())?,
            };
            let data_dir = app.path().app_data_dir()?;
            let (core, settings) = match start_core(&data_dir, events) {
                Ok(started) => started,
                Err(error) => {
                    eprintln!("could not start: {error}");
                    dialogs::report_failed_start(&error, &data_dir);
                    std::process::exit(1);
                }
            };
            apply_appearance(app.handle(), settings.appearance);
            app.manage(core);
            if let Err(error) = update_login_item(app.handle()) {
                eprintln!("could not update the login item: {error}");
            }

            tray::create(app.handle())?;
            windows::set_free_memory_on_close(app.handle(), settings.free_memory_on_close);
            // A window that opens later is ready sooner if it already exists.
            if !opened_at_login() || !settings.free_memory_on_close {
                windows::create_main(app.handle())?;
            }
            if !opened_at_login() {
                windows::show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(windows::on_event)
        .build(tauri::generate_context!())
        .expect("error while building tauri application");
    #[cfg(not(windows))]
    if opened_at_login() {
        app.set_activation_policy(tauri::ActivationPolicy::Accessory);
    }
    app.run(on_run_event);
}

fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        // Veto implicit exits (no code = not from `app.exit`); the tray menu's
        // Quit passes an explicit code and is allowed through.
        RunEvent::ExitRequested {
            code: None, api, ..
        } => api.prevent_exit(),
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::Destroyed,
            ..
        } if label == windows::MAIN => windows::on_removed(app),
        // The user opened the app again while it was running.
        #[cfg(not(windows))]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => windows::show_main(app),
        _ => {}
    }
}

/// Windows starts a second copy when the user opens the app again. The plugin
/// ends that copy and calls this in the first one.
#[cfg(windows)]
fn on_second_copy(app: &AppHandle, args: Vec<String>, _folder: String) {
    if !args.iter().any(|arg| arg == HIDDEN_ARG) {
        windows::show_main(app);
    }
}

/// The login item passes [`HIDDEN_ARG`], so that starting the computer opens no
/// window.
fn opened_at_login() -> bool {
    env::args().any(|arg| arg == HIDDEN_ARG)
}
