//! Opens the app's two windows. Closing the main one only hides it.

use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN: &str = "main";
const SETTINGS: &str = "settings";

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN) {
        bring_to_front(&window);
    }
}

pub fn show_settings(app: &AppHandle) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(SETTINGS) {
        bring_to_front(&window);
        return Ok(());
    }
    // The UI reads the window's label to choose what to draw.
    WebviewWindowBuilder::new(app, SETTINGS, WebviewUrl::default())
        .title("Mailwerk Settings")
        .inner_size(560.0, 560.0)
        .min_inner_size(440.0, 320.0)
        .build()?;
    Ok(())
}

pub fn is_main_focused(app: &AppHandle) -> bool {
    let window = app.get_webview_window(MAIN);
    window.is_some_and(|window| window.is_focused().unwrap_or(false))
}

fn bring_to_front(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}
