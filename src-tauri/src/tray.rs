//! The icon in the macOS menubar or the Windows tray, and its menu.

use std::sync::{Mutex, PoisonError};

use tauri::{
    async_runtime::spawn_blocking,
    image::Image,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Manager, Wry,
};

use crate::{
    app_core::{Core, ServerState},
    windows,
};

const QUIT: &str = if cfg!(windows) {
    "Exit"
} else {
    "Quit Mailwerk"
};

/// The two lines of the menu that show the current state.
struct StateLines {
    server: MenuItem<Wry>,
    unread: MenuItem<Wry>,
    /// Held from reading the state to showing it, so that an older state never
    /// replaces a newer one.
    update: Mutex<()>,
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let line = || MenuItem::new(app, "", false, None::<&str>);
    let lines = StateLines {
        server: line()?,
        unread: line()?,
        update: Mutex::default(),
    };
    let menu = Menu::with_items(
        app,
        &[
            &lines.server,
            &lines.unread,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "open", "Open Mailwerk", true, None::<&str>)?,
            &MenuItem::with_id(app, "open-settings", "Settings…", true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", QUIT, true, None::<&str>)?,
        ],
    )?;
    app.manage(lines);

    let tray = TrayIconBuilder::with_id("main-tray")
        .tooltip("Mailwerk")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => windows::show_main(app),
            "open-settings" => windows::show_settings(app),
            "quit" => app.exit(0),
            _ => {}
        });
    // A template icon is drawn in one color to match the menubar theme.
    #[cfg(not(windows))]
    let tray = tray.icon_templated(Image::from_bytes(include_bytes!("../icons/tray@2x.png"))?);
    // The taskbar can be light or dark, so the icon has its own colors.
    #[cfg(windows)]
    let tray = tray
        .icon(Image::from_bytes(include_bytes!("../icons/32x32.png"))?)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(open_on_left_click);
    tray.build(app)?;
    refresh(app);
    Ok(())
}

#[cfg(windows)]
fn open_on_left_click(tray: &tauri::tray::TrayIcon, event: tauri::tray::TrayIconEvent) {
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};

    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        windows::show_main(tray.app_handle());
    }
}

/// Shows the current server state and unread count. Returns at once, and reads
/// the database on another thread, because a search can hold it for a while.
pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    spawn_blocking(move || update_lines(&app));
}

fn update_lines(app: &AppHandle) {
    if let Err(error) = write_lines(app) {
        eprintln!("could not update the tray menu: {error}");
    }
}

fn write_lines(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    // Mail can arrive while the app is still starting. `create` refreshes
    // again once both exist.
    let (Some(core), Some(lines)) = (app.try_state::<Core>(), app.try_state::<StateLines>()) else {
        return Ok(());
    };
    let _updating = lines.update.lock().unwrap_or_else(PoisonError::into_inner);
    let unread = core.list_mailboxes()?.iter().map(|m| m.unread).sum();
    lines
        .server
        .set_text(describe_server(&core.server_state()))?;
    lines.unread.set_text(describe_unread(unread))?;
    Ok(())
}

fn describe_server(state: &ServerState) -> String {
    match state {
        ServerState::Listening { port } => format!("Listening on port {port}"),
        ServerState::PortTaken {
            port,
            app: Some(app),
        } => format!("Not catching mail: {app} uses port {port}"),
        ServerState::PortTaken { port, app: None } => {
            format!("Not catching mail: port {port} is in use")
        }
        ServerState::Failed { port, reason } => {
            format!("Not catching mail: port {port} failed ({reason})")
        }
    }
}

fn describe_unread(count: u32) -> String {
    match count {
        0 => "No unread messages".to_owned(),
        1 => "1 unread message".to_owned(),
        count => format!("{count} unread messages"),
    }
}
