//! The mail catcher itself: the SMTP server and the stored mail.
//!
//! Nothing in here knows about Tauri. The shell passes in an [`EventSink`] and
//! calls the methods on [`Core`].

mod smtp;
mod store;

#[cfg(test)]
mod tests;

use std::{io, net::Ipv4Addr, path::Path, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::{
    net::{TcpListener, TcpStream},
    task::JoinHandle,
    time::timeout,
};

use store::Store;
pub use store::{Message, MessageSummary};

pub const DEFAULT_PORT: u16 = 2525;

/// Loopback only, so other machines on the network cannot connect.
const HOST: Ipv4Addr = Ipv4Addr::LOCALHOST;

const PORT_CHECK_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("could not create the data folder: {0}")]
    DataFolder(#[from] io::Error),
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
}

/// Receives what happens in the core. Called from the SMTP server's tasks, so
/// implementations must return quickly.
pub trait EventSink: Send + Sync + 'static {
    fn message_stored(&self, message: &MessageSummary);
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ServerState {
    Listening { port: u16 },
    PortTaken { port: u16 },
    Failed { port: u16, reason: String },
}

/// Dropping the core stops the server from accepting connections.
pub struct Core {
    store: Arc<Store>,
    server_state: ServerState,
    server: Option<JoinHandle<()>>,
}

impl Core {
    /// Opens the stored mail and starts the server. A port problem is not an
    /// error, because stored mail stays readable: see [`Core::server_state`].
    pub async fn start(
        data_dir: &Path,
        port: u16,
        sink: Arc<dyn EventSink>,
    ) -> Result<Self, CoreError> {
        std::fs::create_dir_all(data_dir)?;
        let store = Arc::new(Store::open(&data_dir.join("mail.db"))?);

        let (server_state, server) = match listen(port).await {
            Ok(listener) => {
                let server = tokio::spawn(smtp::serve(listener, store.clone(), sink));
                (ServerState::Listening { port }, Some(server))
            }
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                (ServerState::PortTaken { port }, None)
            }
            Err(error) => {
                let reason = error.to_string();
                (ServerState::Failed { port, reason }, None)
            }
        };

        Ok(Self {
            store,
            server_state,
            server,
        })
    }

    pub fn server_state(&self) -> ServerState {
        self.server_state.clone()
    }

    /// Every stored message, newest first.
    pub fn list_messages(&self) -> Result<Vec<MessageSummary>, CoreError> {
        self.store.list_messages()
    }

    /// One message with its envelope and raw source, or `None` if it is gone.
    pub fn open_message(&self, id: i64) -> Result<Option<Message>, CoreError> {
        self.store.open_message(id)
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        if let Some(server) = &self.server {
            server.abort();
        }
    }
}

/// Connects before binding, because binding alone does not reveal every
/// conflict: macOS lets this listener bind beside one that listens on all
/// interfaces, and then sends that app's mail here.
async fn listen(port: u16) -> io::Result<TcpListener> {
    let refused = match timeout(PORT_CHECK_TIMEOUT, TcpStream::connect((HOST, port))).await {
        Ok(Err(error)) => error.kind() == io::ErrorKind::ConnectionRefused,
        _ => false,
    };
    if !refused {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    TcpListener::bind((HOST, port)).await
}
