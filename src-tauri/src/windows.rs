//! Opens the app's window, and shows the Dock icon of macOS while it is open.
//!
//! Closing the window only hides it.

use tauri::{AppHandle, Manager, Window, WindowEvent};

use crate::{app_core::Place, page};

pub const MAIN: &str = "main";

const SHOW_SETTINGS_EVENT: &str = "show-settings";
const SHOW_ABOUT_EVENT: &str = "show-about";
const SHOW_MAIL_EVENT: &str = "show-mail";

/// The Dock icon comes first, because macOS does not focus the windows of an
/// app without one.
pub fn show_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN) else {
        return;
    };
    set_dock_icon(app, true);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Settings is a page of the main window.
pub fn show_settings(app: &AppHandle) {
    page::send(app, SHOW_SETTINGS_EVENT, ());
    show_main(app);
}

/// About is a dialog in the main window.
pub fn show_about(app: &AppHandle) {
    page::send(app, SHOW_ABOUT_EVENT, ());
    show_main(app);
}

/// Selects the mail in the main window, and does not open the window.
pub fn show_place(app: &AppHandle, place: &Place) {
    page::send(app, SHOW_MAIL_EVENT, place);
}

pub fn is_main_focused(app: &AppHandle) -> bool {
    let window = app.get_webview_window(MAIN);
    window.is_some_and(|window| window.is_focused().unwrap_or(false))
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let _ = window.hide();
        api.prevent_close();
        set_dock_icon(window.app_handle(), false);
        #[cfg(windows)]
        crate::notifications::explain_tray_once(window.app_handle());
    }
}

#[cfg(windows)]
fn set_dock_icon(_: &AppHandle, _: bool) {}

#[cfg(not(windows))]
fn set_dock_icon(app: &AppHandle, visible: bool) {
    use tauri::ActivationPolicy;

    let policy = match visible {
        true => ActivationPolicy::Regular,
        false => ActivationPolicy::Accessory,
    };
    if let Err(error) = app.set_activation_policy(policy) {
        eprintln!("could not change the Dock icon: {error}");
    }
}
