//! Turns stored messages into notifications of the system and opens the mail that a
//! clicked one is about.

use std::time::Duration;

use tauri::{async_runtime, AppHandle, Emitter, Manager};
use tauri_plugin_notification::{ActionPerformed, NotificationExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::{
    app_core::{Core, CoreError, MessageSummary, Place},
    windows,
};

/// Messages that arrive this soon after the first share its notification.
const BATCH_WINDOW: Duration = Duration::from_secs(2);

/// More mailboxes than this are counted, not named.
const MAX_NAMED_MAILBOXES: usize = 3;

const SHOW_MAIL_EVENT: &str = "show-mail";

const MESSAGE_ID: &str = "messageId";
const MAILBOX_ID: &str = "mailboxId";

#[derive(Debug, PartialEq, Eq)]
struct Notice {
    title: String,
    body: String,
    /// The message and mailbox to open. `None` opens All mail.
    target: Option<(i64, i64)>,
}

/// Every message sent to the returned channel is part of a notification,
/// unless its mailbox is muted or notifications are off.
pub fn start(
    app: &AppHandle,
) -> tauri_plugin_notification::Result<UnboundedSender<MessageSummary>> {
    let clicked_in = app.clone();
    app.notification()
        .on_action(move |action| open_clicked(&clicked_in, action))?;
    let (sender, arrivals) = tokio::sync::mpsc::unbounded_channel();
    async_runtime::spawn(notify(app.clone(), arrivals));
    Ok(sender)
}

async fn notify(app: AppHandle, mut arrivals: UnboundedReceiver<MessageSummary>) {
    while let Some(first) = arrivals.recv().await {
        tokio::time::sleep(BATCH_WINDOW).await;
        let mut batch = vec![first];
        while let Ok(message) = arrivals.try_recv() {
            batch.push(message);
        }
        if let Err(error) = show(&app, &batch) {
            eprintln!("could not show a notification: {error}");
        }
    }
}

fn show(app: &AppHandle, batch: &[MessageSummary]) -> Result<(), Box<dyn std::error::Error>> {
    if windows::is_main_focused(app) {
        return Ok(());
    }
    let core = app.state::<Core>();
    if !core.settings()?.notifications {
        return Ok(());
    }
    let muted = muted_mailboxes(&core)?;
    let Some(notice) = notice_for(batch, &muted) else {
        return Ok(());
    };
    let mut notification = app
        .notification()
        .builder()
        .title(notice.title)
        .body(notice.body);
    if let Some((message_id, mailbox_id)) = notice.target {
        notification = notification
            .extra(MESSAGE_ID, message_id)
            .extra(MAILBOX_ID, mailbox_id);
    }
    notification.show()?;
    Ok(())
}

/// Says once that closing the window does not quit. Windows apps usually do.
#[cfg(windows)]
pub fn explain_tray_once(app: &AppHandle) {
    let app = app.clone();
    // Off this thread, because a search can hold the database for a while.
    async_runtime::spawn_blocking(move || explain_tray(&app));
}

#[cfg(windows)]
fn explain_tray(app: &AppHandle) {
    if let Err(error) = show_tray_hint(app) {
        eprintln!("could not explain the tray icon: {error}");
    }
}

#[cfg(windows)]
fn show_tray_hint(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    if !app.state::<Core>().take_tray_hint()? {
        return Ok(());
    }
    app.notification()
        .builder()
        .title("Mailwerk is still catching mail")
        .body("To open it or exit, use its icon in the system tray.")
        .show()?;
    Ok(())
}

fn muted_mailboxes(core: &Core) -> Result<Vec<i64>, CoreError> {
    let mailboxes = core.list_mailboxes()?;
    let muted = mailboxes.iter().filter(|mailbox| mailbox.muted);
    Ok(muted.map(|mailbox| mailbox.id).collect())
}

fn notice_for(batch: &[MessageSummary], muted: &[i64]) -> Option<Notice> {
    let messages: Vec<_> = batch
        .iter()
        .filter(|message| !muted.contains(&message.mailbox_id))
        .collect();
    match messages[..] {
        [] => None,
        [message] => Some(Notice {
            title: message.mailbox.clone(),
            body: subject(message).to_owned(),
            target: Some((message.id, message.mailbox_id)),
        }),
        _ => Some(Notice {
            title: format!("{} new messages", messages.len()),
            body: name_mailboxes(&messages),
            target: None,
        }),
    }
}

fn subject(message: &MessageSummary) -> &str {
    let subject = message.subject.as_deref().map(str::trim);
    subject.filter(|s| !s.is_empty()).unwrap_or("(no subject)")
}

fn name_mailboxes(messages: &[&MessageSummary]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for message in messages {
        if !names.contains(&message.mailbox.as_str()) {
            names.push(&message.mailbox);
        }
    }
    let unnamed = names.len().saturating_sub(MAX_NAMED_MAILBOXES);
    names.truncate(MAX_NAMED_MAILBOXES);
    match unnamed {
        0 => names.join(", "),
        unnamed => format!("{} and {unnamed} more", names.join(", ")),
    }
}

fn open_clicked(app: &AppHandle, action: &ActionPerformed) {
    let id = |key| action.notification()?.extra().get(key)?.as_i64();
    let ids = id(MESSAGE_ID).zip(id(MAILBOX_ID));
    windows::show_main(app);
    // Off this thread, because a search can hold the database for a while.
    let app = app.clone();
    async_runtime::spawn_blocking(move || show_place(&app, ids));
}

fn show_place(app: &AppHandle, ids: Option<(i64, i64)>) {
    let place = match ids {
        Some((message_id, mailbox_id)) => app.state::<Core>().find_place(message_id, mailbox_id),
        None => Ok(Place::default()),
    };
    let shown = place.map(|place| app.emit(SHOW_MAIL_EVENT, place));
    if let Err(error) = shown {
        eprintln!("could not find the mail of a notification: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: i64, mailbox: &str, subject: Option<&str>) -> MessageSummary {
        MessageSummary {
            id,
            mailbox_id: mailbox.len() as i64,
            mailbox: mailbox.to_owned(),
            sender: String::new(),
            recipients: Vec::new(),
            subject: subject.map(str::to_owned),
            received_at: String::new(),
            is_read: false,
        }
    }

    #[test]
    fn one_message_names_its_mailbox_and_subject() {
        let notice = notice_for(&[message(7, "shop", Some("Hello"))], &[]).unwrap();
        assert_eq!(notice.title, "shop");
        assert_eq!(notice.body, "Hello");
        assert_eq!(notice.target, Some((7, 4)));

        for subject in [None, Some(" ")] {
            let notice = notice_for(&[message(7, "shop", subject)], &[]).unwrap();
            assert_eq!(notice.body, "(no subject)");
        }
    }

    #[test]
    fn several_messages_share_one_notification() {
        let mut batch = vec![message(1, "a", None), message(2, "bb", None)];
        batch.push(message(3, "a", None));
        let notice = notice_for(&batch, &[]).unwrap();
        assert_eq!(notice.title, "3 new messages");
        assert_eq!(notice.body, "a, bb");
        assert_eq!(notice.target, None);

        batch.extend(["ccc", "dddd", "eeeee"].map(|name| message(4, name, None)));
        assert_eq!(
            notice_for(&batch, &[]).unwrap().body,
            "a, bb, ccc and 2 more"
        );
    }

    #[test]
    fn muted_mailboxes_are_left_out() {
        let batch = [message(1, "shop", Some("Hi")), message(2, "a", None)];
        let shop = 4;
        assert_eq!(notice_for(&batch[..1], &[shop]), None);
        let notice = notice_for(&batch, &[shop]).unwrap();
        assert_eq!((notice.title.as_str(), notice.target), ("a", Some((2, 1))));
    }
}
