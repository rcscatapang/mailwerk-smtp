//! Native dialogs. They block, so call them from async commands only.

use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::app_core::File;

/// Asks before deleting something. `action` names the button that does it.
pub fn confirm_deletion(
    window: &WebviewWindow,
    question: &str,
    detail: &str,
    action: &str,
) -> bool {
    let buttons = MessageDialogButtons::OkCancelCustom(action.to_owned(), "Cancel".to_owned());
    window
        .dialog()
        .message(detail)
        .title(question)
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

pub fn count_messages(count: u32) -> String {
    match count {
        1 => "1 message".to_owned(),
        count => format!("{count} messages"),
    }
}
