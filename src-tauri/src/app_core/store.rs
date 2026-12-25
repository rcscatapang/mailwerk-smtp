//! SQLite store, the only place that touches `mail.db`.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use chrono::{SecondsFormat, Utc};
use mail_parser::MessageParser;
use rusqlite::{
    params,
    types::{FromSql, ToSql},
    Connection, OptionalExtension, Row,
};
use serde::Serialize;

use super::CoreError;

/// The mailbox for mail sent without a username.
const UNSORTED: &str = "Unsorted";

/// Append only. `schema_migrations` records which versions have run.
const MIGRATIONS: &[&str] = &[
    // Raw sources have their own table so that listing never reads them.
    "
    CREATE TABLE mailboxes (
      id INTEGER PRIMARY KEY,
      name TEXT NOT NULL,
      name_key TEXT NOT NULL UNIQUE
    );

    CREATE TABLE messages (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      mailbox_id INTEGER NOT NULL REFERENCES mailboxes(id) ON DELETE CASCADE,
      received_at TEXT NOT NULL,
      size INTEGER NOT NULL,
      envelope_from TEXT NOT NULL,
      envelope_to TEXT NOT NULL,
      sender TEXT NOT NULL,
      subject TEXT
    );
    CREATE INDEX idx_messages_mailbox ON messages (mailbox_id, id);

    CREATE TABLE message_sources (
      message_id INTEGER PRIMARY KEY REFERENCES messages(id) ON DELETE CASCADE,
      raw BLOB NOT NULL
    );
    ",
    "
    CREATE TABLE settings (
      key TEXT PRIMARY KEY,
      value NOT NULL
    );
    ",
];

const SELECT_SUMMARY: &str = "
    SELECT messages.id, mailboxes.name, messages.sender, messages.subject,
           messages.received_at
    FROM messages
    JOIN mailboxes ON mailboxes.id = messages.mailbox_id";

/// A message as the SMTP session received it.
pub struct ReceivedMessage {
    pub username: Option<String>,
    pub envelope_from: String,
    pub envelope_to: Vec<String>,
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: i64,
    pub mailbox: String,
    /// The From header, or the envelope sender when there is none.
    pub sender: String,
    pub subject: Option<String>,
    /// ISO 8601, in UTC.
    pub received_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub summary: MessageSummary,
    pub envelope_from: String,
    /// Every recipient the app named to the server, including Bcc.
    pub envelope_to: Vec<String>,
    /// The bytes the app sent.
    pub raw: Vec<u8>,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        let mut conn = Connection::open(path)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Commits the message and creates its mailbox if this is the first one.
    pub fn add(&self, message: &ReceivedMessage) -> Result<MessageSummary, CoreError> {
        let headers = ListHeaders::parse(message);
        let mailbox = mailbox_name(message.username.as_deref());
        let received_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);

        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let (mailbox_id, mailbox) = find_or_create_mailbox(&tx, mailbox)?;
        tx.execute(
            "INSERT INTO messages
               (mailbox_id, received_at, size, envelope_from, envelope_to, sender, subject)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                mailbox_id,
                received_at,
                message.raw.len() as i64,
                message.envelope_from,
                message.envelope_to.join("\n"),
                headers.sender,
                headers.subject,
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO message_sources (message_id, raw) VALUES (?1, ?2)",
            params![id, message.raw],
        )?;
        tx.commit()?;

        Ok(MessageSummary {
            id,
            mailbox,
            sender: headers.sender,
            subject: headers.subject,
            received_at,
        })
    }

    pub fn list_messages(&self) -> Result<Vec<MessageSummary>, CoreError> {
        let conn = self.conn();
        let mut statement = conn.prepare(&format!("{SELECT_SUMMARY} ORDER BY messages.id DESC"))?;
        let messages = statement
            .query_map([], summary_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(messages)
    }

    pub fn open_message(&self, id: i64) -> Result<Option<Message>, CoreError> {
        let conn = self.conn();
        let Some(summary) = conn
            .query_row(
                &format!("{SELECT_SUMMARY} WHERE messages.id = ?1"),
                [id],
                summary_from_row,
            )
            .optional()?
        else {
            return Ok(None);
        };
        let message = conn.query_row(
            "SELECT messages.envelope_from, messages.envelope_to, message_sources.raw
             FROM messages
             JOIN message_sources ON message_sources.message_id = messages.id
             WHERE messages.id = ?1",
            [id],
            |row| {
                Ok(Message {
                    summary,
                    envelope_from: row.get(0)?,
                    envelope_to: row
                        .get::<_, String>(1)?
                        .lines()
                        .map(str::to_owned)
                        .collect(),
                    raw: row.get(2)?,
                })
            },
        )?;
        Ok(Some(message))
    }

    pub fn port(&self) -> Result<Option<u16>, CoreError> {
        self.setting("port")
    }

    pub fn save_port(&self, port: u16) -> Result<(), CoreError> {
        save_setting(&self.conn(), "port", port)
    }

    fn setting<T: FromSql>(&self, key: &str) -> Result<Option<T>, CoreError> {
        let value = self
            .conn()
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?;
        Ok(value)
    }

    /// Every write is one transaction, which rolls back if its thread panics,
    /// so the connection stays usable after a poisoned lock.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The header fields shown in the message list.
struct ListHeaders {
    sender: String,
    subject: Option<String>,
}

impl ListHeaders {
    fn parse(message: &ReceivedMessage) -> Self {
        let parsed = MessageParser::new().parse(&message.raw);
        let from = parsed
            .as_ref()
            .and_then(|parsed| parsed.from())
            .and_then(|from| from.first());
        let sender = match from.map(|from| (from.name(), from.address())) {
            Some((Some(name), Some(address))) => format!("{name} <{address}>"),
            Some((Some(only), None) | (None, Some(only))) => only.to_owned(),
            Some((None, None)) | None => message.envelope_from.clone(),
        };
        let subject = parsed
            .as_ref()
            .and_then(|parsed| parsed.subject())
            .map(str::to_owned);
        Self { sender, subject }
    }
}

fn migrate(conn: &mut Connection) -> Result<(), CoreError> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY);",
    )?;
    let applied: u32 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    for (version, sql) in (1u32..).zip(MIGRATIONS) {
        if version <= applied {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute(
            "INSERT INTO schema_migrations (version) VALUES (?1)",
            [version],
        )?;
        tx.commit()?;
    }
    Ok(())
}

fn save_setting(conn: &Connection, key: &str, value: impl ToSql) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn mailbox_name(username: Option<&str>) -> &str {
    username
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(UNSORTED)
}

/// Returns the mailbox's id and the spelling it was created with.
fn find_or_create_mailbox(conn: &Connection, name: &str) -> rusqlite::Result<(i64, String)> {
    let key = name.to_lowercase();
    conn.execute(
        "INSERT INTO mailboxes (name, name_key) VALUES (?1, ?2)
         ON CONFLICT (name_key) DO NOTHING",
        [name, &key],
    )?;
    conn.query_row(
        "SELECT id, name FROM mailboxes WHERE name_key = ?1",
        [key],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
}

fn summary_from_row(row: &Row) -> rusqlite::Result<MessageSummary> {
    Ok(MessageSummary {
        id: row.get(0)?,
        mailbox: row.get(1)?,
        sender: row.get(2)?,
        subject: row.get(3)?,
        received_at: row.get(4)?,
    })
}
