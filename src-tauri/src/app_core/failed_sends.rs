//! The messages that apps tried to send and Mailwerk could not keep. They stay
//! in memory, because they matter only while someone is looking for the message.

use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
};

use chrono::{SecondsFormat, Utc};
use serde::Serialize;

/// An app that retries must not fill the memory.
const MAX_KEPT: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedSend {
    /// ISO 8601, in UTC.
    pub failed_at: String,
    /// `None` when the app did not log in.
    pub username: Option<String>,
    pub reason: String,
    /// What the app and the server said, one line each.
    pub conversation: String,
}

#[derive(Default)]
pub struct FailedSends(Mutex<VecDeque<FailedSend>>);

impl FailedSends {
    pub fn add(&self, username: Option<String>, reason: String, conversation: String) {
        let mut kept = self.kept();
        kept.push_front(FailedSend {
            failed_at: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            username,
            reason,
            conversation,
        });
        kept.truncate(MAX_KEPT);
    }

    /// Newest first.
    pub fn list(&self) -> Vec<FailedSend> {
        self.kept().iter().cloned().collect()
    }

    pub fn clear(&self) {
        self.kept().clear();
    }

    fn kept(&self) -> MutexGuard<'_, VecDeque<FailedSend>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
