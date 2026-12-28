//! The app's menu bar, and the keyboard shortcuts of its items.
//!
//! A shortcut in the menu also works while the email preview has the focus,
//! where the window's page receives no keys. Settings lists the same shortcuts,
//! from `shortcuts.ts`.

use tauri::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, Emitter, Wry,
};

use crate::windows;

const MENU_COMMAND_EVENT: &str = "menu-command";

const SETTINGS_ID: &str = "settings";
const ABOUT_ID: &str = "about";

/// An item that the window's page carries out.
struct Command {
    /// One of the `MenuCommand` values in `tauri.ts`.
    id: &'static str,
    text: &'static str,
    /// Tauri ignores keys that it cannot parse.
    keys: &'static str,
}

const fn command(id: &'static str, text: &'static str, keys: &'static str) -> Command {
    Command { id, text, keys }
}

const SEARCH: &[Command] = &[command("search", "Search Messages", "Cmd+F")];

const VIEWS: &[Command] = &[
    command("view-preview", "Preview", "Cmd+1"),
    command("view-text", "Text", "Cmd+2"),
    command("view-html", "HTML", "Cmd+3"),
    command("view-headers", "Headers", "Cmd+4"),
    command("view-raw", "Raw", "Cmd+5"),
    command("view-links", "Links", "Cmd+6"),
    command("view-checks", "Checks", "Cmd+7"),
    command("view-smtp", "SMTP", "Cmd+8"),
];

const PREVIEW: &[Command] = &[
    command(
        "switch-preview-width",
        "Switch Preview Width",
        "Cmd+Shift+M",
    ),
    command(
        "switch-preview-scheme",
        "Switch Preview Dark Mode",
        "Cmd+Shift+D",
    ),
];

const TEXT_SIZE: &[Command] = &[
    command("larger-text", "Larger Text", "Cmd+="),
    command("smaller-text", "Smaller Text", "Cmd+-"),
    command("normal-text", "Normal Text", "Cmd+0"),
];

const MAILBOX: &[Command] = &[
    command("previous-mailbox", "Previous Mailbox", "Cmd+Alt+Up"),
    command("next-mailbox", "Next Mailbox", "Cmd+Alt+Down"),
    command("mark-all-read", "Mark All as Read", "Cmd+Alt+U"),
];

const MESSAGE: &[Command] = &[
    command("previous-message", "Previous Message", "Cmd+Ctrl+Up"),
    command("next-message", "Next Message", "Cmd+Ctrl+Down"),
    command("toggle-read", "Mark as Read or Unread", "Cmd+Shift+U"),
    command("toggle-details", "Show or Hide Details", "Cmd+I"),
    command("save-message", "Save as .eml…", "Cmd+S"),
];

const ALL: [&[Command]; 6] = [SEARCH, VIEWS, PREVIEW, TEXT_SIZE, MAILBOX, MESSAGE];

/// The standard Mac menu with the app's own items added.
pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    let settings = MenuItem::with_id(app, SETTINGS_ID, "Settings…", true, Some("Cmd+,"))?;
    let about = MenuItem::with_id(app, ABOUT_ID, "About Mailwerk", true, None::<&str>)?;
    if let Some(app_submenu) = menu.items()?.first().and_then(|item| item.as_submenu()) {
        // The standard item opens the About panel of macOS.
        app_submenu.remove_at(0)?;
        app_submenu.insert(&about, 0)?;
        // Below "About Mailwerk" and its separator.
        app_submenu.insert_items(&[&settings, &PredefinedMenuItem::separator(app)?], 2)?;
    }
    for item in menu.items()? {
        let Some(submenu) = item.as_submenu() else {
            continue;
        };
        match submenu.text()?.as_str() {
            "Edit" => {
                submenu.append(&PredefinedMenuItem::separator(app)?)?;
                append(app, submenu, SEARCH)?;
            }
            "View" => insert_groups(app, submenu, &[VIEWS, PREVIEW, TEXT_SIZE])?,
            _ => {}
        }
    }
    let mailbox = Submenu::new(app, "Mailbox", true)?;
    append(app, &mailbox, MAILBOX)?;
    let message = Submenu::new(app, "Message", true)?;
    append(app, &message, MESSAGE)?;
    // After the app's own submenu, File, Edit, and View.
    menu.insert_items(&[&mailbox, &message], 4)?;
    Ok(menu)
}

/// Also receives the events of the menubar icon and the right-click menus,
/// which handle their own items.
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    if event.id == SETTINGS_ID {
        windows::show_settings(app);
        return;
    }
    if event.id == ABOUT_ID {
        windows::show_about(app);
        return;
    }
    let Some(command) = ALL.into_iter().flatten().find(|c| event.id == c.id) else {
        return;
    };
    if let Err(error) = app.emit(MENU_COMMAND_EVENT, command.id) {
        eprintln!("could not send {} to the window: {error}", command.id);
    }
}

fn append(app: &AppHandle, submenu: &Submenu<Wry>, commands: &[Command]) -> tauri::Result<()> {
    for command in commands {
        submenu.append(&menu_item(app, command)?)?;
    }
    Ok(())
}

/// Puts the groups at the top, each with a separator below it.
fn insert_groups(
    app: &AppHandle,
    submenu: &Submenu<Wry>,
    groups: &[&[Command]],
) -> tauri::Result<()> {
    let mut position = 0;
    for group in groups {
        for command in *group {
            submenu.insert(&menu_item(app, command)?, position)?;
            position += 1;
        }
        submenu.insert(&PredefinedMenuItem::separator(app)?, position)?;
        position += 1;
    }
    Ok(())
}

fn menu_item(app: &AppHandle, command: &Command) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, command.id, command.text, true, Some(command.keys))
}
