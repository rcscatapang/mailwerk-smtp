//! The SMTP server. It accepts every sender, recipient, and password, and it
//! never delivers anything.

use std::{io, sync::Arc, time::Duration};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use smtp_proto::{Error as ParseError, Request, AUTH_LOGIN, AUTH_PLAIN};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::spawn_blocking,
    time::sleep,
};

use super::{
    store::{ReceivedMessage, Store},
    EventSink,
};

/// Pause after a failed accept, such as when the process is out of file
/// handles, so that the loop does not spin.
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(200);

const OK: &str = "250 OK";
const BAD_SEQUENCE: &str = "503 Bad sequence of commands";
const BAD_CREDENTIALS: &str = "501 Cannot decode the credentials";

pub async fn serve(listener: TcpListener, store: Arc<Store>, sink: Arc<dyn EventSink>) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let session = Session {
                    stream: BufReader::new(stream),
                    store: store.clone(),
                    sink: sink.clone(),
                    username: None,
                    envelope: None,
                };
                tokio::spawn(async move {
                    if let Err(error) = session.run().await {
                        eprintln!("SMTP connection ended early: {error}");
                    }
                });
            }
            Err(error) => {
                eprintln!("could not accept an SMTP connection: {error}");
                sleep(ACCEPT_RETRY_DELAY).await;
            }
        }
    }
}

/// The sender and recipients of the message being sent.
struct Envelope {
    from: String,
    to: Vec<String>,
}

struct Session {
    stream: BufReader<TcpStream>,
    store: Arc<Store>,
    sink: Arc<dyn EventSink>,
    /// Set by a login and kept for every message on this connection.
    username: Option<String>,
    envelope: Option<Envelope>,
}

impl Session {
    async fn run(mut self) -> io::Result<()> {
        self.reply("220 Mailwerk ready").await?;
        loop {
            let line = self.read_line().await?;
            match Request::parse(&mut line.iter()) {
                Ok(Request::Quit) => return self.reply("221 Bye").await,
                Ok(request) => self.handle(request).await?,
                Err(ParseError::UnknownCommand) => self.reply("500 Unknown command").await?,
                Err(ParseError::InvalidSenderAddress | ParseError::InvalidRecipientAddress) => {
                    self.reply("553 Invalid address").await?
                }
                Err(_) => self.reply("501 Syntax error").await?,
            }
        }
    }

    async fn handle<T: AsRef<str>>(&mut self, request: Request<T>) -> io::Result<()> {
        match request {
            Request::Ehlo { .. } => {
                self.envelope = None;
                // No STARTTLS here: Symfony Mailer upgrades whenever it is offered.
                self.reply("250-Mailwerk\r\n250-8BITMIME\r\n250 AUTH PLAIN LOGIN")
                    .await
            }
            Request::Helo { .. } => {
                self.envelope = None;
                self.reply("250 Mailwerk").await
            }
            Request::Auth {
                mechanism,
                initial_response,
            } => self.log_in(mechanism, initial_response.as_ref()).await,
            Request::Mail { from } => {
                self.envelope = Some(Envelope {
                    from: from.address.as_ref().to_owned(),
                    to: Vec::new(),
                });
                self.reply(OK).await
            }
            Request::Rcpt { to } => match &mut self.envelope {
                Some(envelope) => {
                    envelope.to.push(to.address.as_ref().to_owned());
                    self.reply(OK).await
                }
                None => self.reply(BAD_SEQUENCE).await,
            },
            Request::Data => match self.envelope.take_if(|envelope| !envelope.to.is_empty()) {
                Some(envelope) => self.receive(envelope).await,
                None => self.reply(BAD_SEQUENCE).await,
            },
            Request::Rset => {
                self.envelope = None;
                self.reply(OK).await
            }
            Request::Noop { .. } => self.reply(OK).await,
            _ => self.reply("502 Command not supported").await,
        }
    }

    /// Any password is accepted. The username chooses the mailbox.
    async fn log_in(&mut self, mechanism: u64, initial_response: &str) -> io::Result<()> {
        let username = match mechanism {
            AUTH_PLAIN => self.plain_username(initial_response).await?,
            AUTH_LOGIN => self.login_username(initial_response).await?,
            _ => return self.reply("504 Use PLAIN or LOGIN").await,
        };
        match username {
            Some(username) => {
                self.username = Some(username);
                self.reply("235 Logged in").await
            }
            None => self.reply(BAD_CREDENTIALS).await,
        }
    }

    /// PLAIN sends `authorization NUL username NUL password` in one response.
    async fn plain_username(&mut self, initial_response: &str) -> io::Result<Option<String>> {
        let credentials = if initial_response.is_empty() {
            self.prompt("334 ").await?
        } else {
            decode(initial_response)
        };
        let username = credentials.and_then(|text| text.split('\0').nth(1).map(str::to_owned));
        Ok(username)
    }

    /// LOGIN sends the username and then the password. An empty password
    /// arrives as an empty line.
    async fn login_username(&mut self, initial_response: &str) -> io::Result<Option<String>> {
        let username = if initial_response.is_empty() {
            self.prompt("334 VXNlcm5hbWU6").await?
        } else {
            decode(initial_response)
        };
        if username.is_none() {
            return Ok(None);
        }
        let password = self.prompt("334 UGFzc3dvcmQ6").await?;
        Ok(username.filter(|_| password.is_some()))
    }

    async fn prompt(&mut self, challenge: &str) -> io::Result<Option<String>> {
        self.reply(challenge).await?;
        let line = self.read_line().await?;
        Ok(decode(&String::from_utf8_lossy(&line)))
    }

    async fn receive(&mut self, envelope: Envelope) -> io::Result<()> {
        self.reply("354 End with <CRLF>.<CRLF>").await?;
        let message = ReceivedMessage {
            username: self.username.clone(),
            envelope_from: envelope.from,
            envelope_to: envelope.to,
            raw: self.read_message().await?,
        };

        let store = self.store.clone();
        let stored = spawn_blocking(move || store.add(&message)).await?;
        match stored {
            Ok(summary) => {
                self.sink.message_stored(&summary);
                self.reply("250 Stored").await
            }
            Err(error) => {
                eprintln!("could not store a message: {error}");
                self.reply("451 Could not store the message").await
            }
        }
    }

    /// Reads up to the line that holds a single dot. Clients double a dot that
    /// starts a line, so one is removed here.
    async fn read_message(&mut self) -> io::Result<Vec<u8>> {
        let mut raw = Vec::new();
        loop {
            let line = self.read_line().await?;
            let at_line_start = raw.is_empty() || raw.ends_with(b"\r\n");
            match line.strip_prefix(b".") {
                Some(b"\r\n") if at_line_start => return Ok(raw),
                Some(rest) if at_line_start => raw.extend_from_slice(rest),
                _ => raw.extend_from_slice(&line),
            }
        }
    }

    /// One line with its line ending. A closed connection is an error, so a
    /// message that was cut off is never stored.
    async fn read_line(&mut self) -> io::Result<Vec<u8>> {
        let mut line = Vec::new();
        self.stream.read_until(b'\n', &mut line).await?;
        if line.ends_with(b"\n") {
            Ok(line)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }

    async fn reply(&mut self, text: &str) -> io::Result<()> {
        self.stream
            .write_all(format!("{text}\r\n").as_bytes())
            .await
    }
}

fn decode(response: &str) -> Option<String> {
    let bytes = BASE64.decode(response.trim_end()).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
