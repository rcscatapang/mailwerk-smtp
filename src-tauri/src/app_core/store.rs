//! SQLite store, the only place that touches `mail.db`.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, PoisonError},
};

use chrono::{SecondsFormat, Utc};
use rusqlite::{
    params,
    types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef},
    Connection, OptionalExtension, Row,
};
use serde::{Deserialize, Serialize};

use super::{
    checks::{self, Checks},
    links::{self, Link},
    mime::{Attachment, Content, Header, StoredFields},
    CoreError,
};

const DEFAULT_MESSAGE_LIMIT: u32 = 500;

/// The mailbox for mail sent without a username.
const NO_PROJECT: &str = "No project";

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
    "
    ALTER TABLE messages ADD COLUMN is_read INTEGER NOT NULL DEFAULT 0;
    CREATE INDEX idx_messages_unread ON messages (mailbox_id) WHERE is_read = 0;
    ",
    // An index without its own copy of the text. The row ID is the message ID.
    // `Store::index_missing` fills it for mail stored before this version.
    "
    CREATE VIRTUAL TABLE message_search USING fts5 (
      subject, sender, recipients, body,
      content = '', contentless_delete = 1,
      tokenize = 'unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER messages_delete_search AFTER DELETE ON messages BEGIN
      DELETE FROM message_search WHERE rowid = old.id;
    END;
    ",
    "
    ALTER TABLE mailboxes ADD COLUMN muted INTEGER NOT NULL DEFAULT 0;
    ",
    // The mailbox for mail without a username had this name before. Keeps it if
    // a project already uses the new one.
    "
    UPDATE OR IGNORE mailboxes SET name = 'No project', name_key = 'no project'
    WHERE name_key = 'unsorted';
    ",
    // `AUTOINCREMENT` keeps the ID of a deleted mailbox from going to a new
    // one, because the window and old notifications may still hold it. Also
    // restores the spelling of a "No project" that a project created.
    "
    CREATE TABLE new_mailboxes (
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      name TEXT NOT NULL,
      name_key TEXT NOT NULL UNIQUE,
      muted INTEGER NOT NULL DEFAULT 0
    );
    INSERT INTO new_mailboxes (id, name, name_key, muted)
      SELECT id, name, name_key, muted FROM mailboxes;
    DROP TABLE mailboxes;
    ALTER TABLE new_mailboxes RENAME TO mailboxes;
    UPDATE mailboxes SET name = 'No project' WHERE name_key = 'no project';
    ",
    // Stays empty for mail stored before this version.
    "
    ALTER TABLE messages ADD COLUMN conversation TEXT;
    ",
];

const SELECT_SUMMARY: &str = "
    SELECT messages.id, mailboxes.id, mailboxes.name, messages.sender,
           messages.envelope_to, messages.subject, messages.received_at,
           messages.is_read
    FROM messages
    JOIN mailboxes ON mailboxes.id = messages.mailbox_id";

/// A message as the SMTP session received it.
pub struct ReceivedMessage {
    pub username: Option<String>,
    pub envelope_from: String,
    pub envelope_to: Vec<String>,
    pub raw: Vec<u8>,
    /// What the app and the server said, one line each.
    pub conversation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Whether previews load images and fonts from the network.
    pub remote_content: bool,
    /// How many messages each mailbox keeps. At least 1.
    pub message_limit: u32,
    /// Whether new mail shows a notification.
    pub notifications: bool,
    pub appearance: Appearance,
    /// Whether closing the window removes it instead of hiding it.
    pub free_memory_on_close: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    /// Follows the system.
    #[default]
    System,
    Light,
    Dark,
}

impl ToSql for Appearance {
    fn to_sql(&self, value: Assign) -> rusqlite::Result<()> {
        let name = match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        };
        name.to_sql(value)
    }
}

impl FromSql for Appearance {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_str()? {
            "system" => Ok(Self::System),
            "light" => Ok(Self::Light),
            "dark" => Ok(Self::Dark),
            _ => Err(FromSqlError::InvalidType),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Mailbox {
    pub id: i64,
    pub name: String,
    pub unread: u32,
    /// New mail in a muted mailbox shows no notification.
    pub muted: bool,
}

/// What to show: a message in its mailbox, a mailbox, or All mail.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub mailbox_id: Option<i64>,
    pub message_id: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: i64,
    pub mailbox_id: i64,
    pub mailbox: String,
    /// The From header, or the envelope sender when there is none.
    pub sender: String,
    /// Every recipient the app named to the server, including Bcc.
    pub recipients: Vec<String>,
    pub subject: Option<String>,
    /// ISO 8601, in UTC.
    pub received_at: String,
    pub is_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    #[serde(flatten)]
    pub summary: MessageSummary,
    pub envelope_from: String,
    /// Recipients that the To and Cc headers do not name, such as Bcc.
    pub hidden_recipients: Vec<String>,
    pub message_id: Option<String>,
    /// The Date header, in ISO 8601.
    pub sent_at: Option<String>,
    /// The To header, with names.
    pub to: Vec<String>,
    /// The Cc header, with names.
    pub cc: Vec<String>,
    /// The Reply-To header, with names.
    pub reply_to: Vec<String>,
    pub size: usize,
    pub text: Option<String>,
    pub html: Option<String>,
    pub headers: Vec<Header>,
    pub attachments: Vec<Attachment>,
    pub links: Vec<Link>,
    /// The links of the List-Unsubscribe header. Never requested, because that
    /// could unsubscribe someone.
    pub unsubscribe_links: Vec<String>,
    pub checks: Checks,
    /// What the app and the server said, one line each. `None` for mail stored
    /// before Mailwerk kept it.
    pub conversation: Option<String>,
}

/// How agents connect. Kept while agent access is off, so that turning it on
/// again needs no new setup.
#[derive(Clone)]
pub struct AgentSettings {
    pub enabled: bool,
    pub port: u16,
    pub token: String,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, CoreError> {
        let mut conn = Connection::open(path)?;
        // Off while a migration replaces a table, because dropping the old one
        // would delete every row that refers to it.
        conn.pragma_update(None, "foreign_keys", "OFF")?;
        migrate(&mut conn)?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let store = Self {
            conn: Mutex::new(conn),
        };
        store.index_missing()?;
        Ok(store)
    }

    /// Commits the message and creates its mailbox if this is the first one.
    pub fn add(&self, message: &ReceivedMessage) -> Result<MessageSummary, CoreError> {
        let fields = StoredFields::parse(&message.raw);
        let sender = fields
            .sender
            .unwrap_or_else(|| message.envelope_from.clone());
        let subject = fields.subject;
        let mailbox = mailbox_name(message.username.as_deref());
        let received_at = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);

        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let (mailbox_id, mailbox) = find_or_create_mailbox(&tx, mailbox)?;
        tx.execute(
            "INSERT INTO messages
               (mailbox_id, received_at, size, envelope_from, envelope_to, sender, subject,
                conversation)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                mailbox_id,
                received_at,
                message.raw.len() as i64,
                message.envelope_from,
                message.envelope_to.join("\n"),
                sender,
                subject,
                message.conversation,
            ],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO message_sources (message_id, raw) VALUES (?1, ?2)",
            params![id, message.raw],
        )?;
        let recipients = message.envelope_to.join("\n");
        index(&tx, id, &subject, &sender, &recipients, &fields.body)?;
        delete_oldest(&tx, mailbox_id, message_limit(&tx)?)?;
        tx.commit()?;

        Ok(MessageSummary {
            id,
            mailbox_id,
            mailbox,
            sender,
            recipients: message.envelope_to.clone(),
            subject,
            received_at,
            is_read: false,
        })
    }

    pub fn list_mailboxes(&self) -> Result<Vec<Mailbox>, CoreError> {
        let conn = self.conn();
        let mut statement = conn.prepare(
            "SELECT id, name,
                    (SELECT COUNT(*) FROM messages
                     WHERE mailbox_id = mailboxes.id AND is_read = 0),
                    muted
             FROM mailboxes
             ORDER BY name_key",
        )?;
        let mailboxes = statement
            .query_map([], |row| {
                Ok(Mailbox {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    unread: row.get(2)?,
                    muted: row.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(mailboxes)
    }

    /// The mailbox that mail sent with this username goes to, if it exists.
    pub fn find_mailbox(&self, username: &str) -> Result<Option<i64>, CoreError> {
        let key = mailbox_name(Some(username)).to_lowercase();
        let sql = "SELECT id FROM mailboxes WHERE name_key = ?1";
        let id = self.conn().query_row(sql, [key], |row| row.get(0));
        Ok(id.optional()?)
    }

    pub fn list_messages(&self, mailbox_id: Option<i64>) -> Result<Vec<MessageSummary>, CoreError> {
        let conn = self.conn();
        let mut statement = conn.prepare(&format!(
            "{SELECT_SUMMARY}
             WHERE ?1 IS NULL OR messages.mailbox_id = ?1
             ORDER BY messages.id DESC"
        ))?;
        let messages = statement
            .query_map([mailbox_id], summary_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(messages)
    }

    /// Returns whether this changed the message.
    pub fn set_read(&self, id: i64, read: bool) -> Result<bool, CoreError> {
        let changed = self.conn().execute(
            "UPDATE messages SET is_read = ?2 WHERE id = ?1 AND is_read <> ?2",
            params![id, read],
        )?;
        Ok(changed > 0)
    }

    /// Returns whether any message was unread.
    pub fn mark_all_read(&self, mailbox_id: Option<i64>) -> Result<bool, CoreError> {
        let changed = self.conn().execute(
            "UPDATE messages SET is_read = 1
             WHERE is_read = 0 AND (?1 IS NULL OR mailbox_id = ?1)",
            [mailbox_id],
        )?;
        Ok(changed > 0)
    }

    /// Returns whether this changed the mailbox.
    pub fn set_muted(&self, id: i64, muted: bool) -> Result<bool, CoreError> {
        let changed = self.conn().execute(
            "UPDATE mailboxes SET muted = ?2 WHERE id = ?1 AND muted <> ?2",
            params![id, muted],
        )?;
        Ok(changed > 0)
    }

    /// The message if it still exists, else its mailbox, else All mail.
    pub fn find_place(&self, message_id: i64, mailbox_id: i64) -> Result<Place, CoreError> {
        let place = self.conn().query_row(
            "SELECT (SELECT id FROM mailboxes WHERE id = ?2),
                    (SELECT id FROM messages WHERE id = ?1)",
            [message_id, mailbox_id],
            |row| {
                Ok(Place {
                    mailbox_id: row.get(0)?,
                    message_id: row.get(1)?,
                })
            },
        )?;
        Ok(place)
    }

    /// Returns whether the message existed.
    pub fn delete_message(&self, id: i64) -> Result<bool, CoreError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM messages WHERE id = ?1", [id])?;
        Ok(deleted > 0)
    }

    /// Returns whether the mailbox had messages.
    pub fn clear_mailbox(&self, id: i64) -> Result<bool, CoreError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM messages WHERE mailbox_id = ?1", [id])?;
        Ok(deleted > 0)
    }

    /// Returns whether the mailbox existed.
    pub fn delete_mailbox(&self, id: i64) -> Result<bool, CoreError> {
        let deleted = self
            .conn()
            .execute("DELETE FROM mailboxes WHERE id = ?1", [id])?;
        Ok(deleted > 0)
    }

    /// Finds messages that contain every word of `text`, newest first. The last
    /// letters of a word may be missing. Blank text finds every message.
    pub fn search(
        &self,
        mailbox_id: Option<i64>,
        text: &str,
    ) -> Result<Vec<MessageSummary>, CoreError> {
        if text.trim().is_empty() {
            return self.list_messages(mailbox_id);
        }
        let conn = self.conn();
        let mut statement = conn.prepare(&format!(
            "{SELECT_SUMMARY}
             WHERE (?1 IS NULL OR messages.mailbox_id = ?1)
               AND messages.id IN
                 (SELECT rowid FROM message_search WHERE message_search MATCH ?2)
             ORDER BY messages.id DESC"
        ))?;
        let messages = statement
            .query_map(params![mailbox_id, search_query(text)], summary_from_row)?
            .collect::<Result<_, _>>()?;
        Ok(messages)
    }

    fn index_missing(&self) -> Result<(), CoreError> {
        let conn = self.conn();
        let missing: Vec<i64> = conn
            .prepare("SELECT id FROM messages WHERE id NOT IN (SELECT rowid FROM message_search)")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for id in missing {
            let (sender, recipients, raw): (String, String, Vec<u8>) = conn.query_row(
                "SELECT messages.sender, messages.envelope_to, message_sources.raw
                 FROM messages
                 JOIN message_sources ON message_sources.message_id = messages.id
                 WHERE messages.id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
            let fields = StoredFields::parse(&raw);
            index(
                &conn,
                id,
                &fields.subject,
                &sender,
                &recipients,
                &fields.body,
            )?;
        }
        Ok(())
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
        let (envelope_from, conversation, raw): (String, Option<String>, Vec<u8>) = conn
            .query_row(
                "SELECT messages.envelope_from, messages.conversation, message_sources.raw
             FROM messages
             JOIN message_sources ON message_sources.message_id = messages.id
             WHERE messages.id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )?;
        drop(conn);

        let content = Content::parse(&raw);
        let is_named = |recipient: &String| {
            let mut named = content.named_recipients.iter();
            named.any(|name| name.eq_ignore_ascii_case(recipient))
        };
        let recipients = summary.recipients.iter();
        let hidden_recipients = recipients.filter(|r| !is_named(r)).cloned().collect();
        let links = links::list(content.html.as_deref(), content.text.as_deref());
        let checks = checks::run(&content, &links);
        Ok(Some(Message {
            summary,
            envelope_from,
            hidden_recipients,
            links,
            unsubscribe_links: content.unsubscribe_links,
            checks,
            conversation,
            message_id: content.message_id,
            sent_at: content.sent_at,
            to: content.to,
            cc: content.cc,
            reply_to: content.reply_to,
            size: raw.len(),
            text: content.text,
            html: content.html,
            headers: content.headers,
            attachments: content.attachments,
        }))
    }

    pub fn raw_source(&self, id: i64) -> Result<Option<Vec<u8>>, CoreError> {
        let raw = self
            .conn()
            .query_row(
                "SELECT raw FROM message_sources WHERE message_id = ?1",
                [id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(raw)
    }

    pub fn port(&self) -> Result<Option<u16>, CoreError> {
        setting(&self.conn(), "port")
    }

    pub fn save_port(&self, port: u16) -> Result<(), CoreError> {
        save_setting(&self.conn(), "port", port)
    }

    pub fn settings(&self) -> Result<Settings, CoreError> {
        let conn = self.conn();
        Ok(Settings {
            remote_content: setting(&conn, "remote_content")?.unwrap_or(true),
            message_limit: message_limit(&conn)?,
            notifications: setting(&conn, "notifications")?.unwrap_or(true),
            appearance: setting(&conn, "appearance")?.unwrap_or_default(),
            free_memory_on_close: setting(&conn, "free_memory_on_close")?.unwrap_or(false),
        })
    }

    /// Also deletes the messages over the limit. Returns whether there were
    /// any.
    pub fn save_settings(&self, settings: &Settings) -> Result<bool, CoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        save_setting(&tx, "remote_content", settings.remote_content)?;
        save_setting(&tx, "message_limit", settings.message_limit)?;
        save_setting(&tx, "notifications", settings.notifications)?;
        save_setting(&tx, "appearance", settings.appearance)?;
        save_setting(&tx, "free_memory_on_close", settings.free_memory_on_close)?;
        let mailbox_ids: Vec<i64> = tx
            .prepare("SELECT id FROM mailboxes")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        let mut deleted = 0;
        for mailbox_id in mailbox_ids {
            deleted += delete_oldest(&tx, mailbox_id, settings.message_limit)?;
        }
        tx.commit()?;
        Ok(deleted > 0)
    }

    /// Records that the hint was shown. `false` when it already was.
    pub fn take_tray_hint(&self) -> Result<bool, CoreError> {
        let added = self.conn().execute(
            "INSERT INTO settings (key, value) VALUES ('tray_hint_shown', 1)
             ON CONFLICT (key) DO NOTHING",
            [],
        )?;
        Ok(added > 0)
    }

    /// `None` until agent access is first turned on.
    pub fn agent_settings(&self) -> Result<Option<AgentSettings>, CoreError> {
        let conn = self.conn();
        let (Some(enabled), Some(port), Some(token)) = (
            setting(&conn, "agent_access")?,
            setting(&conn, "agent_port")?,
            setting(&conn, "agent_token")?,
        ) else {
            return Ok(None);
        };
        Ok(Some(AgentSettings {
            enabled,
            port,
            token,
        }))
    }

    pub fn save_agent_settings(&self, settings: &AgentSettings) -> Result<(), CoreError> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        save_setting(&tx, "agent_access", settings.enabled)?;
        save_setting(&tx, "agent_port", settings.port)?;
        save_setting(&tx, "agent_token", &settings.token)?;
        tx.commit()?;
        Ok(())
    }

    /// How many messages a limit would delete.
    pub fn count_over_limit(&self, limit: u32) -> Result<u32, CoreError> {
        let count = self.conn().query_row(
            "SELECT COALESCE(SUM(MAX(total - ?1, 0)), 0)
             FROM (SELECT COUNT(*) AS total FROM messages GROUP BY mailbox_id)",
            [limit],
            |row| row.get(0),
        )?;
        Ok(count)
    }

    /// Every write is one transaction, which rolls back if its thread panics,
    /// so the connection stays usable after a poisoned lock.
    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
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
    if applied as usize > MIGRATIONS.len() {
        return Err(CoreError::NewerDatabase);
    }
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

fn setting<T: FromSql>(conn: &Connection, key: &str) -> Result<Option<T>, CoreError> {
    let value = conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(value)
}

fn message_limit(conn: &Connection) -> Result<u32, CoreError> {
    Ok(setting(conn, "message_limit")?.unwrap_or(DEFAULT_MESSAGE_LIMIT))
}

/// Keeps the newest `limit` messages of a mailbox. Returns how many it deleted.
fn delete_oldest(conn: &Connection, mailbox_id: i64, limit: u32) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM messages
         WHERE mailbox_id = ?1 AND id <=
           (SELECT id FROM messages WHERE mailbox_id = ?1
            ORDER BY id DESC LIMIT 1 OFFSET ?2)",
        params![mailbox_id, limit],
    )
}

fn save_setting(conn: &Connection, key: &str, value: impl ToSql) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn index(
    conn: &Connection,
    message_id: i64,
    subject: &Option<String>,
    sender: &str,
    recipients: &str,
    body: &str,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO message_search (rowid, subject, sender, recipients, body)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![message_id, subject, sender, recipients, body],
    )?;
    Ok(())
}

/// Quotes each word, so that SQLite reads none of them as search syntax. The
/// `*` matches words that start with it.
fn search_query(text: &str) -> String {
    let words = text.split(|c: char| c.is_whitespace() || c == '\0');
    words
        .filter(|word| !word.is_empty())
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(" ")
}

/// "No project" always has this spelling, because the window looks for it.
fn mailbox_name(username: Option<&str>) -> &str {
    username
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.eq_ignore_ascii_case(NO_PROJECT))
        .unwrap_or(NO_PROJECT)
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
        mailbox_id: row.get(1)?,
        mailbox: row.get(2)?,
        sender: row.get(3)?,
        recipients: row
            .get::<_, String>(4)?
            .lines()
            .map(str::to_owned)
            .collect(),
        subject: row.get(5)?,
        received_at: row.get(6)?,
        is_read: row.get(7)?,
    })
}
