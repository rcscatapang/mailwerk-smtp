//! Sends events to the page in the main window. An event waits while there is
//! no page, or while it is still loading.

use std::sync::{Mutex, MutexGuard, PoisonError};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};

/// Which events the page listens to.
#[derive(Default)]
pub struct Page(Mutex<Listeners>);

#[derive(Default)]
struct Listeners {
    names: Vec<String>,
    /// The last event sent before the page listened to it.
    waiting: Option<PageEvent>,
}

#[derive(Debug, Clone, PartialEq)]
struct PageEvent {
    name: &'static str,
    payload: Value,
}

impl Page {
    /// The page is gone, and the next one listens to nothing yet.
    pub fn reset(&self) {
        *self.lock() = Listeners::default();
    }

    fn lock(&self) -> MutexGuard<'_, Listeners> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Listeners {
    /// Returns the event if the page can receive it now, and keeps it if not.
    fn send(&mut self, event: PageEvent) -> Option<PageEvent> {
        if self.names.iter().any(|name| name == event.name) {
            return Some(event);
        }
        self.waiting = Some(event);
        None
    }

    /// Returns the event that waited for this.
    fn add(&mut self, name: &str) -> Option<PageEvent> {
        self.names.push(name.to_owned());
        self.waiting.take_if(|event| event.name == name)
    }
}

pub fn send(app: &AppHandle, name: &'static str, payload: impl Serialize) {
    let payload = match serde_json::to_value(payload) {
        Ok(payload) => payload,
        Err(error) => {
            eprintln!("could not write {name}: {error}");
            return;
        }
    };
    let event = app.state::<Page>().lock().send(PageEvent { name, payload });
    emit(app, event);
}

/// The page listens to `event` from now on, so it gets one that waited.
#[tauri::command]
pub fn deliver_waiting_event(app: AppHandle, event: &str) {
    let waited = app.state::<Page>().lock().add(event);
    emit(&app, waited);
}

fn emit(app: &AppHandle, event: Option<PageEvent>) {
    let Some(PageEvent { name, payload }) = event else {
        return;
    };
    if let Err(error) = app.emit(name, payload) {
        eprintln!("could not send {name} to the window: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(name: &'static str) -> PageEvent {
        PageEvent {
            name,
            payload: Value::Null,
        }
    }

    #[test]
    fn an_event_waits_until_the_page_listens_to_it() {
        let mut page = Listeners::default();
        assert_eq!(page.send(event("about")), None);
        assert_eq!(page.send(event("mail")), None);

        assert_eq!(page.add("about"), None, "a later event won");
        assert_eq!(page.add("mail"), Some(event("mail")));
        assert_eq!(page.add("mail"), None, "sent twice");

        assert_eq!(page.send(event("mail")), Some(event("mail")));
    }
}
