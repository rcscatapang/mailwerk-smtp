//! The app's menu bar, and the keyboard shortcuts of its items.
//!
//! A shortcut in the menu also works while the email preview has the focus,
//! where the window's page receives no keys. On Windows, `webview2.rs` does
//! that. Settings lists the same shortcuts, from `shortcuts.ts`.

use tauri::{
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu},
    AppHandle, Emitter, Wry,
};

use crate::windows;

const MENU_COMMAND_EVENT: &str = "menu-command";

const SETTINGS: Command = command("settings", "Settings…", "CmdOrCtrl+,");
const ABOUT_ID: &str = "about";
#[cfg(windows)]
const EXIT_ID: &str = "exit";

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

/// The first is for macOS. Windows uses Ctrl+Alt to type characters on many
/// keyboards, so it needs others.
const fn keys(mac: &'static str, windows: &'static str) -> &'static str {
    if cfg!(windows) {
        windows
    } else {
        mac
    }
}

const SEARCH: &[Command] = &[command("search", "Search Messages", "CmdOrCtrl+F")];

const VIEWS: &[Command] = &[
    command("view-preview", "Preview", "CmdOrCtrl+1"),
    command("view-text", "Text", "CmdOrCtrl+2"),
    command("view-html", "HTML", "CmdOrCtrl+3"),
    command("view-headers", "Headers", "CmdOrCtrl+4"),
    command("view-raw", "Raw", "CmdOrCtrl+5"),
    command("view-links", "Links", "CmdOrCtrl+6"),
    command("view-checks", "Checks", "CmdOrCtrl+7"),
    command("view-smtp", "SMTP", "CmdOrCtrl+8"),
];

const PREVIEW: &[Command] = &[
    command(
        "switch-preview-width",
        "Switch Preview Width",
        "CmdOrCtrl+Shift+M",
    ),
    command(
        "switch-preview-scheme",
        "Switch Preview Dark Mode",
        "CmdOrCtrl+Shift+D",
    ),
];

const TEXT_SIZE: &[Command] = &[
    command("larger-text", "Larger Text", "CmdOrCtrl+="),
    command("smaller-text", "Smaller Text", "CmdOrCtrl+-"),
    command("normal-text", "Normal Text", "CmdOrCtrl+0"),
];

const MAILBOX: &[Command] = &[
    command(
        "previous-mailbox",
        "Previous Mailbox",
        keys("Cmd+Alt+Up", "Alt+Up"),
    ),
    command(
        "next-mailbox",
        "Next Mailbox",
        keys("Cmd+Alt+Down", "Alt+Down"),
    ),
    command(
        "mark-all-read",
        "Mark All as Read",
        keys("Cmd+Alt+U", "Ctrl+Shift+A"),
    ),
];

const MESSAGE: &[Command] = &[
    command(
        "previous-message",
        "Previous Message",
        keys("Cmd+Ctrl+Up", "Ctrl+Up"),
    ),
    command(
        "next-message",
        "Next Message",
        keys("Cmd+Ctrl+Down", "Ctrl+Down"),
    ),
    command("toggle-read", "Mark as Read or Unread", "CmdOrCtrl+Shift+U"),
    command("toggle-details", "Show or Hide Details", "CmdOrCtrl+I"),
    command("save-message", "Save as .eml…", "CmdOrCtrl+S"),
];

const ALL: [&[Command]; 6] = [SEARCH, VIEWS, PREVIEW, TEXT_SIZE, MAILBOX, MESSAGE];

/// The standard Mac menu with the app's own items added.
#[cfg(not(windows))]
pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::default(app)?;
    let settings = menu_item(app, &SETTINGS)?;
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

#[cfg(windows)]
pub fn create(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let separator = PredefinedMenuItem::separator(app)?;
    let exit = MenuItem::with_id(app, EXIT_ID, "Exit", true, None::<&str>)?;
    let file = Submenu::new(app, "File", true)?;
    file.append_items(&[&menu_item(app, &SETTINGS)?, &separator, &exit])?;

    let edit = Submenu::new(app, "Edit", true)?;
    edit.append_items(&[
        &PredefinedMenuItem::undo(app, None)?,
        &PredefinedMenuItem::redo(app, None)?,
        &PredefinedMenuItem::separator(app)?,
        &PredefinedMenuItem::cut(app, None)?,
        &PredefinedMenuItem::copy(app, None)?,
        &PredefinedMenuItem::paste(app, None)?,
        &PredefinedMenuItem::select_all(app, None)?,
        &PredefinedMenuItem::separator(app)?,
    ])?;
    append(app, &edit, SEARCH)?;

    let view = Submenu::new(app, "View", true)?;
    append(app, &view, VIEWS)?;
    view.append(&PredefinedMenuItem::separator(app)?)?;
    append(app, &view, PREVIEW)?;
    view.append(&PredefinedMenuItem::separator(app)?)?;
    append(app, &view, TEXT_SIZE)?;

    let mailbox = Submenu::new(app, "Mailbox", true)?;
    append(app, &mailbox, MAILBOX)?;
    let message = Submenu::new(app, "Message", true)?;
    append(app, &message, MESSAGE)?;

    let help = Submenu::new(app, "Help", true)?;
    let about = MenuItem::with_id(app, ABOUT_ID, "About Mailwerk", true, None::<&str>)?;
    help.append(&about)?;
    Menu::with_items(app, &[&file, &edit, &view, &mailbox, &message, &help])
}

/// Also receives the events of the tray icon and the right-click menus, which
/// handle their own items.
pub fn on_event(app: &AppHandle, event: MenuEvent) {
    run(app, event.id.as_ref());
}

/// Does nothing for the ID of another menu's item.
pub fn run(app: &AppHandle, id: &str) {
    if id == SETTINGS.id {
        windows::show_settings(app);
        return;
    }
    if id == ABOUT_ID {
        windows::show_about(app);
        return;
    }
    #[cfg(windows)]
    if id == EXIT_ID {
        app.exit(0);
        return;
    }
    if let Some(command) = ALL.into_iter().flatten().find(|c| id == c.id) {
        send(app, command.id);
    }
}

/// `command` is one of the `MenuCommand` values in `tauri.ts`.
pub fn send(app: &AppHandle, command: &str) {
    if let Err(error) = app.emit(MENU_COMMAND_EVENT, command) {
        eprintln!("could not send {command} to the window: {error}");
    }
}

fn append(app: &AppHandle, submenu: &Submenu<Wry>, commands: &[Command]) -> tauri::Result<()> {
    for command in commands {
        submenu.append(&menu_item(app, command)?)?;
    }
    Ok(())
}

/// Puts the groups at the top, each with a separator below it.
#[cfg(not(windows))]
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

/// The keys held at one time. `key` is a virtual key code of Windows.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keys {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: u32,
}

/// The ID of the menu item that has exactly these keys.
#[cfg(any(windows, test))]
pub fn item_with_keys(pressed: Keys) -> Option<&'static str> {
    let mut commands = ALL.into_iter().flatten().chain([&SETTINGS]);
    let command = commands.find(|command| parse_keys(command.keys) == Some(pressed))?;
    Some(command.id)
}

#[cfg(any(windows, test))]
fn parse_keys(text: &str) -> Option<Keys> {
    // The names in the Windows API.
    const VK_UP: u32 = 0x26;
    const VK_DOWN: u32 = 0x28;
    const VK_OEM_PLUS: u32 = 0xBB;
    const VK_OEM_COMMA: u32 = 0xBC;
    const VK_OEM_MINUS: u32 = 0xBD;

    let mut keys = Keys {
        ctrl: false,
        alt: false,
        shift: false,
        key: 0,
    };
    for word in text.split('+') {
        match word {
            "CmdOrCtrl" | "Ctrl" => keys.ctrl = true,
            "Alt" => keys.alt = true,
            "Shift" => keys.shift = true,
            "Up" => keys.key = VK_UP,
            "Down" => keys.key = VK_DOWN,
            "=" => keys.key = VK_OEM_PLUS,
            "," => keys.key = VK_OEM_COMMA,
            "-" => keys.key = VK_OEM_MINUS,
            // The code of a letter or digit is its ASCII code.
            word if word.len() == 1 => keys.key = word.as_bytes()[0].into(),
            _ => return None,
        }
    }
    Some(keys)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_item_with_exactly_the_pressed_keys() {
        let ctrl = |key: u32| Keys {
            ctrl: true,
            alt: false,
            shift: false,
            key,
        };
        let u = u32::from(b'U');
        assert_eq!(item_with_keys(ctrl(b'1'.into())), Some("view-preview"));
        assert_eq!(item_with_keys(ctrl(0xBC)), Some("settings"));
        let ctrl_shift = Keys {
            shift: true,
            ..ctrl(u)
        };
        assert_eq!(item_with_keys(ctrl_shift), Some("toggle-read"));
        assert_eq!(item_with_keys(ctrl(u)), None);
        // Many keyboards send Ctrl+Alt for AltGr, which types characters.
        let alt_gr = Keys {
            alt: true,
            ..ctrl(b'1'.into())
        };
        assert_eq!(item_with_keys(alt_gr), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_knows_the_keys_of_every_item() {
        for command in ALL.into_iter().flatten().chain([&SETTINGS]) {
            let keys = parse_keys(command.keys).expect(command.keys);
            assert_eq!(item_with_keys(keys), Some(command.id));
        }
    }
}
