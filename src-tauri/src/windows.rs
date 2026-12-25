//! Opens the app's two windows, and shows the Dock icon while one is open.
//!
//! Closing the main window only hides it.

use tauri::{
    ActivationPolicy, AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

const MAIN: &str = "main";
const SETTINGS: &str = "settings";

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        bring_to_front(&window);
    }
}

pub fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        bring_to_front(&window);
        return;
    }
    // The UI reads the window's label to choose what to draw.
    let window = WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::default())
        .title("Mailwerk Settings")
        .inner_size(560.0, 640.0)
        .min_inner_size(440.0, 320.0)
        .build();
    match window {
        Ok(window) => bring_to_front(&window),
        Err(error) => eprintln!("could not open Settings: {error}"),
    }
}

pub fn is_main_focused(app: &AppHandle) -> bool {
    let window = app.get_webview_window(MAIN);
    window.is_some_and(|window| window.is_focused().unwrap_or(false))
}

pub fn on_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } if window.label() == MAIN => {
            let _ = window.hide();
            api.prevent_close();
            hide_dock_icon_after(window);
        }
        WindowEvent::Destroyed => hide_dock_icon_after(window),
        _ => {}
    }
}

/// The Dock icon comes first, because macOS does not focus the windows of an
/// app without one.
fn bring_to_front(window: &WebviewWindow) {
    set_dock_icon(window.app_handle(), true);
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Hides the Dock icon if `closed` was the last open window.
fn hide_dock_icon_after(closed: &Window) {
    let app = closed.app_handle();
    let mut others = app
        .webview_windows()
        .into_values()
        .filter(|window| window.label() != closed.label());
    if !others.any(|window| is_open(&window)) {
        set_dock_icon(app, false);
    }
}

fn is_open(window: &WebviewWindow) -> bool {
    // macOS does not count a minimized window as visible.
    window.is_visible().unwrap_or(false) || window.is_minimized().unwrap_or(false)
}

fn set_dock_icon(app: &AppHandle, visible: bool) {
    let policy = match visible {
        true => ActivationPolicy::Regular,
        false => ActivationPolicy::Accessory,
    };
    if let Err(error) = app.set_activation_policy(policy) {
        eprintln!("could not change the Dock icon: {error}");
    }
}
