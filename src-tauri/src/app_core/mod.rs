//! The core of Mailwerk: the SMTP server, the stored mail, and the MCP endpoint
//! that lets agents read it.
//!
//! Nothing in here knows about Tauri. The shell passes in an [`EventSink`] and
//! calls the methods on [`Core`].

mod checks;
mod failed_sends;
mod file_name;
mod html_features;
mod links;
mod mcp;
mod mime;
mod port_owner;
mod preview;
mod smtp;
mod store;
mod test_email;

#[cfg(test)]
mod tests;

use std::{
    future::Future,
    io, mem,
    net::Ipv4Addr,
    path::Path,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Serialize;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinHandle,
    time::timeout,
};

pub use checks::{Checks, Feature, Level, Problem};
pub use failed_sends::FailedSend;
use failed_sends::FailedSends;
pub use links::{CheckedLink, Link, LinkResult};
pub use mime::{Attachment, Header};
pub use preview::{Resource, SCHEME as PREVIEW_SCHEME};
use store::{AgentSettings, Store};
pub use store::{Appearance, Mailbox, Message, MessageSummary, Place, Settings};

pub const DEFAULT_PORT: u16 = 2525;

/// Where the search for the MCP endpoint's port starts.
pub const DEFAULT_AGENT_PORT: u16 = 2526;

const TOKEN_BYTES: usize = 32;

/// Ports below this one need administrator rights.
const LOWEST_PORT: u16 = 1024;

/// Loopback only, so other machines on the network cannot connect.
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("could not create the data folder: {0}")]
    DataFolder(#[from] io::Error),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("a newer version of Mailwerk saved this mail. Install the latest version to open it")]
    NewerDatabase,
    #[error("the port must be from {LOWEST_PORT} to {}", u16::MAX)]
    InvalidPort,
    #[error("a mailbox must keep at least 1 message")]
    InvalidMessageLimit,
    #[error("Mailwerk is not listening, so it cannot receive a test email")]
    NotListening,
    #[error("could not send the test email: {0}")]
    TestEmail(io::Error),
    #[error("could not check the links: {0}")]
    LinkCheck(reqwest::Error),
    #[error("could not create the agent token: {0}")]
    AgentToken(getrandom::Error),
    #[error(
        "agents are disconnected, but that could not be saved, so they can connect again after \
         Mailwerk restarts: {0}"
    )]
    AgentsOffNotSaved(Box<CoreError>),
}

/// Receives what happens in the core. Called from the SMTP server's tasks, so
/// implementations must return quickly.
pub trait EventSink: Send + Sync + 'static {
    fn message_stored(&self, message: &MessageSummary);
    /// Mailboxes or messages were changed or removed.
    fn messages_changed(&self);
    fn server_state_changed(&self, state: &ServerState);
    fn failed_sends_changed(&self);
    fn settings_changed(&self, settings: &Settings);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ServerState {
    Listening {
        port: u16,
    },
    /// `app` is `None` when the system does not say which app holds the port.
    PortTaken {
        port: u16,
        app: Option<String>,
    },
    Failed {
        port: u16,
        reason: String,
    },
}

impl ServerState {
    fn port(&self) -> u16 {
        match self {
            Self::Listening { port } | Self::PortTaken { port, .. } | Self::Failed { port, .. } => {
                *port
            }
        }
    }
}

/// How agents reach the MCP endpoint, and whether it is running.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentAccess {
    pub server: ServerState,
    pub token: String,
}

/// A file to save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Dropping the core stops the server from accepting connections.
pub struct Core {
    store: Arc<Store>,
    failed_sends: Arc<FailedSends>,
    sink: Arc<dyn EventSink>,
    server: Mutex<Server>,
    /// Held while the port changes, so that two changes cannot overlap.
    port_change: tokio::sync::Mutex<()>,
    default_agent_port: u16,
    /// `None` while agent access is off.
    agent: Mutex<Option<AgentServer>>,
    /// Held while agent access changes, so that two changes cannot overlap.
    agent_change: tokio::sync::Mutex<()>,
}

struct AgentServer {
    server: Server,
    /// The endpoint checks each request against the latest value.
    token: watch::Sender<String>,
}

struct Server {
    state: ServerState,
    /// Accepts connections. `None` unless the state is `Listening`.
    task: Option<JoinHandle<()>>,
}

impl Core {
    /// Opens the stored mail and starts the server on the saved port, or on
    /// `default_port` when none was saved. A port problem is not an error,
    /// because stored mail stays readable: see [`Core::server_state`].
    ///
    /// Agent access starts if it was on. See [`Core::agent_access`].
    pub async fn start(
        data_dir: &Path,
        default_port: u16,
        default_agent_port: u16,
        sink: Arc<dyn EventSink>,
    ) -> Result<Self, CoreError> {
        std::fs::create_dir_all(data_dir)?;
        let store = Arc::new(Store::open(&data_dir.join("mail.db"))?);
        let port = store.port()?.unwrap_or(default_port);
        let failed_sends = Arc::default();
        let server = start_smtp(port, &store, &failed_sends, &sink).await;
        let saved = store.agent_settings()?;
        let agent = if let Some(settings) = saved.filter(|settings| settings.enabled) {
            Some(start_mcp(settings.port, &store, settings.token).await)
        } else {
            None
        };

        Ok(Self {
            store,
            failed_sends,
            sink,
            server: Mutex::new(server),
            port_change: tokio::sync::Mutex::default(),
            default_agent_port,
            agent: Mutex::new(agent),
            agent_change: tokio::sync::Mutex::default(),
        })
    }

    pub fn server_state(&self) -> ServerState {
        self.server().state.clone()
    }

    /// Moves the server to `port` and saves it. Passing the current port tries
    /// it again. Returns the state of `port`: if that is not `Listening`,
    /// nothing changed and a server that was running still is.
    pub async fn change_port(&self, port: u16) -> Result<ServerState, CoreError> {
        if port < LOWEST_PORT {
            return Err(CoreError::InvalidPort);
        }
        let _changing = self.port_change.lock().await;
        let listening = ServerState::Listening { port };
        if self.server_state() == listening {
            return Ok(listening);
        }

        let server = start_smtp(port, &self.store, &self.failed_sends, &self.sink).await;
        if server.state != listening {
            return Ok(server.state.clone());
        }
        self.store.save_port(port)?;
        let old = mem::replace(&mut *self.server(), server);
        old.stop().await;
        self.sink.server_state_changed(&listening);
        Ok(listening)
    }

    /// `None` while agent access is off, which is the default.
    pub fn agent_access(&self) -> Option<AgentAccess> {
        self.agent().as_ref().map(AgentServer::access)
    }

    /// Lets agents read mail through the MCP endpoint, or stops them at once.
    /// Turning it on again retries a port that was taken. The port and token
    /// never change here once they are chosen.
    pub async fn set_agent_access(&self, enabled: bool) -> Result<Option<AgentAccess>, CoreError> {
        let _changing = self.agent_change.lock().await;
        if !enabled {
            // First, so that a problem with the database keeps no agent connected.
            self.replace_agent(None).await;
            let saved = self.save_agents_off();
            saved.map_err(|error| CoreError::AgentsOffNotSaved(Box::new(error)))?;
            return Ok(None);
        }

        if let Some(access) = self.agent_access() {
            if matches!(access.server, ServerState::Listening { .. }) {
                return Ok(Some(access));
            }
        }
        let agent = if let Some(settings) = self.store.agent_settings()? {
            start_mcp(settings.port, &self.store, settings.token).await
        } else {
            start_mcp_from(self.default_agent_port, &self.store, new_token()?).await
        };
        self.use_agent_server(agent).await
    }

    fn save_agents_off(&self) -> Result<(), CoreError> {
        let Some(mut settings) = self.store.agent_settings()? else {
            return Ok(());
        };
        settings.enabled = false;
        self.store.save_agent_settings(&settings)
    }

    /// Moves the MCP endpoint to the next port that no app holds. Agents must
    /// then be connected again. Does nothing while agent access is off.
    pub async fn move_agent_port(&self) -> Result<Option<AgentAccess>, CoreError> {
        let _changing = self.agent_change.lock().await;
        let Some(AgentAccess { server, token }) = self.agent_access() else {
            return Ok(None);
        };
        let next = server.port().saturating_add(1);
        let agent = start_mcp_from(next, &self.store, token).await;
        self.use_agent_server(agent).await
    }

    /// Refuses the old token from the next request on. Agents must then be
    /// connected again. Does nothing while agent access is off.
    pub async fn replace_agent_token(&self) -> Result<Option<AgentAccess>, CoreError> {
        let _changing = self.agent_change.lock().await;
        let Some(AgentAccess { server, .. }) = self.agent_access() else {
            return Ok(None);
        };
        let token = new_token()?;
        self.store.save_agent_settings(&AgentSettings {
            enabled: true,
            port: server.port(),
            token: token.clone(),
        })?;
        if let Some(agent) = &*self.agent() {
            agent.token.send_replace(token);
        }
        Ok(self.agent_access())
    }

    async fn use_agent_server(&self, agent: AgentServer) -> Result<Option<AgentAccess>, CoreError> {
        let access = agent.access();
        self.store.save_agent_settings(&AgentSettings {
            enabled: true,
            port: access.server.port(),
            token: access.token.clone(),
        })?;
        self.replace_agent(Some(agent)).await;
        Ok(Some(access))
    }

    /// Returns once the old endpoint is closed.
    async fn replace_agent(&self, agent: Option<AgentServer>) {
        let old = mem::replace(&mut *self.agent(), agent);
        if let Some(old) = old {
            old.server.stop().await;
        }
    }

    fn agent(&self) -> MutexGuard<'_, Option<AgentServer>> {
        self.agent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends an email through the server, to the mailbox "test".
    pub async fn send_test_email(&self) -> Result<(), CoreError> {
        let ServerState::Listening { port } = self.server_state() else {
            return Err(CoreError::NotListening);
        };
        test_email::send(port).await.map_err(CoreError::TestEmail)
    }

    /// The messages that apps could not send since Mailwerk started, newest
    /// first.
    pub fn failed_sends(&self) -> Vec<FailedSend> {
        self.failed_sends.list()
    }

    pub fn clear_failed_sends(&self) {
        self.failed_sends.clear();
        self.sink.failed_sends_changed();
    }

    pub fn settings(&self) -> Result<Settings, CoreError> {
        self.store.settings()
    }

    /// Whether to explain the tray icon. `true` only the first time.
    pub fn take_tray_hint(&self) -> Result<bool, CoreError> {
        self.store.take_tray_hint()
    }

    /// Saves the settings and deletes the messages over a lowered limit.
    pub fn update_settings(&self, settings: &Settings) -> Result<(), CoreError> {
        if settings.message_limit == 0 {
            return Err(CoreError::InvalidMessageLimit);
        }
        let deleted = self.store.save_settings(settings)?;
        self.sink.settings_changed(settings);
        self.report_change(deleted);
        Ok(())
    }

    /// How many stored messages a limit would delete.
    pub fn count_over_limit(&self, limit: u32) -> Result<u32, CoreError> {
        self.store.count_over_limit(limit)
    }

    /// The message's HTML with the policy to serve it under, or `None` when
    /// it has none.
    pub fn preview_document(&self, id: i64) -> Result<Option<Resource>, CoreError> {
        let remote_content = self.store.settings()?.remote_content;
        let raw = self.store.raw_source(id)?;
        Ok(raw.and_then(|raw| preview::document(&raw, remote_content)))
    }

    /// A file embedded in the message's HTML.
    pub fn preview_part(&self, id: i64, index: usize) -> Result<Option<Resource>, CoreError> {
        let raw = self.store.raw_source(id)?;
        Ok(raw.and_then(|raw| preview::part(&raw, index)))
    }

    fn server(&self) -> MutexGuard<'_, Server> {
        self.server.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every mailbox, by name.
    pub fn list_mailboxes(&self) -> Result<Vec<Mailbox>, CoreError> {
        self.store.list_mailboxes()
    }

    /// The messages in one mailbox, or in all of them, newest first.
    pub fn list_messages(&self, mailbox_id: Option<i64>) -> Result<Vec<MessageSummary>, CoreError> {
        self.store.list_messages(mailbox_id)
    }

    /// The messages that contain every word of `text`, newest first.
    pub fn search(
        &self,
        mailbox_id: Option<i64>,
        text: &str,
    ) -> Result<Vec<MessageSummary>, CoreError> {
        self.store.search(mailbox_id, text)
    }

    /// One message, or `None` if it is gone.
    pub fn open_message(&self, id: i64) -> Result<Option<Message>, CoreError> {
        self.store.open_message(id)
    }

    pub fn set_read(&self, id: i64, read: bool) -> Result<(), CoreError> {
        let changed = self.store.set_read(id, read)?;
        self.report_change(changed);
        Ok(())
    }

    /// Marks one mailbox as read, or all of them.
    pub fn mark_all_read(&self, mailbox_id: Option<i64>) -> Result<(), CoreError> {
        let changed = self.store.mark_all_read(mailbox_id)?;
        self.report_change(changed);
        Ok(())
    }

    pub fn set_muted(&self, mailbox_id: i64, muted: bool) -> Result<(), CoreError> {
        let changed = self.store.set_muted(mailbox_id, muted)?;
        self.report_change(changed);
        Ok(())
    }

    /// What to show for a message that may have been deleted since.
    pub fn find_place(&self, message_id: i64, mailbox_id: i64) -> Result<Place, CoreError> {
        self.store.find_place(message_id, mailbox_id)
    }

    pub fn delete_message(&self, id: i64) -> Result<(), CoreError> {
        let changed = self.store.delete_message(id)?;
        self.report_change(changed);
        Ok(())
    }

    /// Deletes a mailbox's messages and keeps the mailbox.
    pub fn clear_mailbox(&self, id: i64) -> Result<(), CoreError> {
        let changed = self.store.clear_mailbox(id)?;
        self.report_change(changed);
        Ok(())
    }

    /// Deletes a mailbox and its messages. It returns when its project sends
    /// mail again.
    pub fn delete_mailbox(&self, id: i64) -> Result<(), CoreError> {
        let changed = self.store.delete_mailbox(id)?;
        self.report_change(changed);
        Ok(())
    }

    fn report_change(&self, changed: bool) {
        if changed {
            self.sink.messages_changed();
        }
    }

    /// The bytes the app sent, or `None` if the message is gone.
    pub fn raw_source(&self, id: i64) -> Result<Option<Vec<u8>>, CoreError> {
        self.store.raw_source(id)
    }

    /// Requests each web link of a message, which can use up one-time links.
    /// Nothing else in the core sends a request.
    pub async fn check_links(&self, id: i64) -> Result<Vec<CheckedLink>, CoreError> {
        let Some(message) = self.open_message(id)? else {
            return Ok(Vec::new());
        };
        let checked = links::check(&message.links).await;
        checked.map_err(CoreError::LinkCheck)
    }

    /// The message as an `.eml` file, or `None` if it is gone.
    pub fn message_file(&self, id: i64) -> Result<Option<File>, CoreError> {
        let (Some(message), Some(bytes)) = (self.open_message(id)?, self.raw_source(id)?) else {
            return Ok(None);
        };
        let name = file_name::for_message(message.summary.subject.as_deref());
        Ok(Some(File { name, bytes }))
    }

    /// One of the message's attachments, or `None` if there is no such part.
    pub fn attachment(&self, id: i64, part: u32) -> Result<Option<File>, CoreError> {
        let (Some(message), Some(raw)) = (self.open_message(id)?, self.raw_source(id)?) else {
            return Ok(None);
        };
        let mut attachments = message.attachments.into_iter();
        let listed = attachments.find(|attachment| attachment.part == part);
        let file = listed.and_then(|listed| {
            Some(File {
                name: listed.name,
                bytes: mime::attachment_bytes(&raw, part)?,
            })
        });
        Ok(file)
    }
}

async fn start_smtp(
    port: u16,
    store: &Arc<Store>,
    failed_sends: &Arc<FailedSends>,
    sink: &Arc<dyn EventSink>,
) -> Server {
    let (store, failed_sends, sink) = (store.clone(), failed_sends.clone(), sink.clone());
    let serve = |listener| smtp::serve(listener, store, failed_sends, sink);
    Server::start(port, serve).await
}

async fn start_mcp(port: u16, store: &Arc<Store>, token: String) -> AgentServer {
    let (token, current_token) = watch::channel(token);
    let store = store.clone();
    let serve = |listener| mcp::serve(listener, store, current_token);
    let server = Server::start(port, serve).await;
    AgentServer { server, token }
}

/// Starts the MCP endpoint on the first port that no app holds, from `port`
/// upward.
async fn start_mcp_from(mut port: u16, store: &Arc<Store>, token: String) -> AgentServer {
    loop {
        let agent = start_mcp(port, store, token.clone()).await;
        let taken = matches!(agent.server.state, ServerState::PortTaken { .. });
        if !taken || port == u16::MAX {
            return agent;
        }
        port += 1;
    }
}

fn new_token() -> Result<String, CoreError> {
    let mut bytes = [0; TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(CoreError::AgentToken)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

impl AgentServer {
    fn access(&self) -> AgentAccess {
        AgentAccess {
            server: self.server.state.clone(),
            token: self.token.borrow().clone(),
        }
    }
}

impl Server {
    async fn start<F>(port: u16, serve: impl FnOnce(TcpListener) -> F) -> Self
    where
        F: Future<Output = ()> + Send + 'static,
    {
        match listen(port).await {
            Ok(listener) => Self {
                state: ServerState::Listening { port },
                task: Some(tokio::spawn(serve(listener))),
            },
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                let app = port_owner::find(port).await;
                Self {
                    state: ServerState::PortTaken { port, app },
                    task: None,
                }
            }
            Err(error) => {
                let reason = error.to_string();
                Self {
                    state: ServerState::Failed { port, reason },
                    task: None,
                }
            }
        }
    }

    /// Returns once the port is closed. The SMTP server still finishes and
    /// stores the messages it is receiving. The MCP endpoint drops its
    /// connections.
    async fn stop(mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            let _ = task.await;
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(task) = &self.task {
            task.abort();
        }
    }
}

/// Checks the port before binding, because binding alone does not reveal every
/// conflict: the system lets this listener bind beside one that listens on all
/// interfaces, and then sends that app's mail here.
async fn listen(port: u16) -> io::Result<TcpListener> {
    if is_taken(port).await {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    TcpListener::bind((HOST, port)).await
}

/// An app that listens accepts at once. A free port refuses at once on macOS,
/// and after two seconds on Windows, so there a slow answer means it is free.
async fn is_taken(port: u16) -> bool {
    const LIMIT: Duration = Duration::from_millis(if cfg!(windows) { 250 } else { 1000 });

    match timeout(LIMIT, TcpStream::connect((HOST, port))).await {
        Ok(Ok(_)) => true,
        Ok(Err(error)) => error.kind() != io::ErrorKind::ConnectionRefused,
        Err(_) => !cfg!(windows),
    }
}
