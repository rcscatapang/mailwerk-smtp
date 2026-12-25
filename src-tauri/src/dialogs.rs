//! Native dialogs. They block, so call them from async commands only.

use tauri::WebviewWindow;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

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

pub fn count_messages(count: usize) -> String {
    match count {
        1 => "1 message".to_owned(),
        count => format!("{count} messages"),
    }
}
