//! Native dialogs. They block, so call them from async commands only, except
//! for [`report_failed_start`].

use std::path::Path;

use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::app_core::{CoreError, File};

/// Asks before deleting something. `action` names the button that does it.
pub fn confirm_deletion(
    window: &WebviewWindow,
    question: &str,
    detail: &str,
    action: &str,
) -> bool {
    let buttons = MessageDialogButtons::OkCancelCustom(action.to_owned(), "Cancel".to_owned());
    // Windows shows the title in the small title bar of the dialog.
    let (title, message) = if cfg!(windows) {
        ("Mailwerk", format!("{question}\n\n{detail}"))
    } else {
        (question, detail.to_owned())
    };
    window
        .dialog()
        .message(message)
        .title(title)
        .kind(MessageDialogKind::Warning)
        .buttons(buttons)
        .parent(window)
        .blocking_show()
}

/// Asks where to save `file` and writes it there. Returns `false` if the user
/// cancels.
pub fn save(window: &WebviewWindow, file: &File) -> Result<bool, String> {
    let chosen = window
        .dialog()
        .file()
        .set_parent(window)
        .set_file_name(&file.name)
        .blocking_save_file();
    let Some(chosen) = chosen else {
        return Ok(false);
    };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    std::fs::write(&path, &file.bytes)
        .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
    Ok(true)
}

/// Says why Mailwerk cannot start. The system shows the alert, because the
/// dialogs of the app need its event loop, and that would let the window call
/// commands that have no database.
pub fn report_failed_start(error: &CoreError, data_dir: &Path) {
    let detail = format!(
        "Reason: {error}.\n\nYour mail is in {}. To start without it, move that file to another \
         folder and open Mailwerk again.",
        data_dir.join("mail.db").display()
    );
    alert("Mailwerk cannot open your mail", &detail);
}

#[cfg(not(windows))]
fn alert(title: &str, detail: &str) {
    let script = "on run argv
        display alert (item 1 of argv) message (item 2 of argv) \
        as critical buttons {\"Quit\"} default button 1
    end run";
    let shown = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script, title, detail])
        .status();
    if let Err(error) = shown {
        eprintln!("could not show an alert: {error}");
    }
}

#[cfg(windows)]
fn alert(title: &str, detail: &str) {
    use ::windows::{
        core::HSTRING,
        Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR},
    };

    let (title, detail) = (HSTRING::from(title), HSTRING::from(detail));
    // SAFETY: both strings live until the user closes the message box.
    unsafe { MessageBoxW(None, &detail, &title, MB_ICONERROR) };
}

pub fn count_messages(count: u32) -> String {
    match count {
        1 => "1 message".to_owned(),
        count => format!("{count} messages"),
    }
}
