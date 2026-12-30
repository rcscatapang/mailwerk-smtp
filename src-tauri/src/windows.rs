//! Opens the app's window, and shows the Dock icon of macOS while it is open.
//!
//! Closing the window hides it, so that it opens at once the next time. If the
//! user chose to free its memory, closing removes it, and opening creates it
//! again.

use std::{
    error::Error,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, MutexGuard, PoisonError,
    },
};

use tauri::{
    async_runtime::spawn_blocking, AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::{
    app_core::{Core, Place},
    frame::Frame,
    page::{self, Page},
};

pub const MAIN: &str = "main";

const SHOW_SETTINGS_EVENT: &str = "show-settings";
const SHOW_ABOUT_EVENT: &str = "show-about";
const SHOW_MAIL_EVENT: &str = "show-mail";

/// What outlives the window when closing removes it.
#[derive(Default)]
pub struct MainWindow {
    /// A copy of the setting, because closing must not wait for the database.
    free_memory_on_close: AtomicBool,
    frame: Mutex<Frame>,
    removal: Mutex<Removal>,
    /// Held while the window is created, so that two clicks create one window.
    creating: Mutex<()>,
}

/// Tauri still returns the window for a moment after it closed.
#[derive(Default, PartialEq)]
enum Removal {
    #[default]
    None,
    Started,
    /// The user opened the window again before it was gone.
    StartedThenOpen,
}

pub fn set_free_memory_on_close(app: &AppHandle, enabled: bool) {
    let main = app.state::<MainWindow>();
    main.free_memory_on_close.store(enabled, Ordering::Relaxed);
}

/// The Dock icon comes first, because macOS does not focus the windows of an
/// app without one.
pub fn show_main(app: &AppHandle) {
    set_dock_icon(app, true);
    if opens_after_removal(app) {
        return;
    }
    if let Some(window) = app.get_webview_window(MAIN) {
        reveal(&window);
        return;
    }
    // On another thread, because WebView2 cannot create a window while an event
    // is handled.
    let app = app.clone();
    spawn_blocking(move || create_and_reveal(&app));
}

/// Makes `on_removed` open the window, if it is being removed now.
fn opens_after_removal(app: &AppHandle) -> bool {
    let main = app.state::<MainWindow>();
    let mut removal = lock(&main.removal);
    if *removal == Removal::None {
        return false;
    }
    *removal = Removal::StartedThenOpen;
    true
}

fn create_and_reveal(app: &AppHandle) {
    match create_main(app) {
        Ok(window) => reveal(&window),
        Err(error) => {
            eprintln!("could not open the window: {error}");
            set_dock_icon(app, false);
        }
    }
}

fn reveal(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Creates the window, still hidden, or returns the one that exists.
pub fn create_main(app: &AppHandle) -> Result<WebviewWindow, Box<dyn Error>> {
    let main = app.state::<MainWindow>();
    let _creating = lock(&main.creating);
    if let Some(window) = app.get_webview_window(MAIN) {
        return Ok(window);
    }
    let windows = &app.config().app.windows;
    let config = windows
        .iter()
        .find(|window| window.label == MAIN)
        .ok_or(tauri::Error::WindowNotFound)?;
    let appearance = app.state::<Core>().settings()?.appearance;
    // Read first, because the new window reports its own frame.
    let frame = *lock(&main.frame);
    let window = WebviewWindowBuilder::from_config(app, config)?
        .theme(crate::theme(appearance))
        .build()?;
    #[cfg(windows)]
    crate::webview2::handle_events(&window)?;
    if let Err(error) = frame.restore(&window) {
        eprintln!("could not move the window to its last place: {error}");
    }
    Ok(window)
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
    let app = window.app_handle();
    let main = app.state::<MainWindow>();
    match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => update_frame(window, &main),
        WindowEvent::CloseRequested { api, .. } => {
            if main.free_memory_on_close.load(Ordering::Relaxed) {
                update_frame(window, &main);
                app.state::<Page>().reset();
                *lock(&main.removal) = Removal::Started;
            } else {
                let _ = window.hide();
                api.prevent_close();
            }
            set_dock_icon(app, false);
            #[cfg(windows)]
            crate::notifications::explain_tray_once(app);
        }
        _ => {}
    }
}

fn update_frame(window: &Window, main: &MainWindow) {
    if let Err(error) = lock(&main.frame).update(window) {
        eprintln!("could not read the place of the window: {error}");
    }
}

/// Tauri no longer returns the window now.
pub fn on_removed(app: &AppHandle) {
    let removal = std::mem::take(&mut *lock(&app.state::<MainWindow>().removal));
    if removal == Removal::StartedThenOpen {
        show_main(app);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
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
