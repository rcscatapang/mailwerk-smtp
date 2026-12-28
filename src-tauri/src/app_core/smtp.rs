//! The SMTP server. It accepts every sender, recipient, and password, and it
//! never delivers anything.

use std::{io, sync::Arc, time::Duration};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use smtp_proto::{Error as ParseError, Request, AUTH_LOGIN, AUTH_PLAIN};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::spawn_blocking,
    time::{sleep, timeout},
};

use super::{
    failed_sends::FailedSends,
    store::{ReceivedMessage, Store},
    EventSink,
};

/// Pause after a failed accept, such as when the process is out of file
/// handles, so that the loop does not spin.
const ACCEPT_RETRY_DELAY: Duration = Duration::from_millis(200);

/// The largest message accepted, 25 MB.
pub const MAX_MESSAGE_SIZE: usize = 25 * 1024 * 1024;

/// The most bytes read at once, and the longest command accepted.
const MAX_LINE_LENGTH: usize = 64 * 1024;

const IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The first byte of a TLS connection. No SMTP command starts with it.
const TLS_HANDSHAKE: u8 = 0x16;

/// The most lines kept of a conversation, and the most characters of a line.
const MAX_CONVERSATION_LINES: usize = 500;
const MAX_CONVERSATION_LINE: usize = 500;

const OK: &str = "250 OK";
const STORED: &str = "250 Stored";
const BAD_SEQUENCE: &str = "503 Bad sequence of commands";
const TOO_LARGE: &str = "552 The message is larger than 25 MB";
const BAD_CREDENTIALS: &str = "501 Cannot decode the credentials";
const BAD_LOGIN_METHOD: &str = "504 Use PLAIN or LOGIN";
const NO_TLS: &str = "502 TLS is not supported";

const USES_TLS: &str = "The app asked for an encrypted connection, which Mailwerk does not \
    offer. Turn off TLS and SSL in the app's mail settings.";

pub async fn serve(
    listener: TcpListener,
    store: Arc<Store>,
    failed_sends: Arc<FailedSends>,
    sink: Arc<dyn EventSink>,
) {
    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let session = Session {
                    stream: BufReader::new(stream),
                    store: store.clone(),
                    failed_sends: failed_sends.clone(),
                    sink: sink.clone(),
                    username: None,
                    envelope: None,
                    conversation: Conversation::default(),
                    refusal: None,
                    is_login_refused: false,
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

/// What the app and the server said, without passwords or message contents.
#[derive(Default)]
struct Conversation {
    lines: Vec<String>,
    /// How many of the lines, up to the login, belong to every message on this
    /// connection.
    opening: usize,
    /// Set after the first message. Some apps greet again before each message,
    /// and those lines must not pile up in the opening.
    is_opening_over: bool,
}

impl Conversation {
    fn add(&mut self, speaker: &str, text: &str) {
        for line in text.lines() {
            match self.lines.len() {
                ..MAX_CONVERSATION_LINES => {
                    let line: String = line.chars().take(MAX_CONVERSATION_LINE).collect();
                    self.lines.push(format!("{speaker}: {line}"));
                }
                MAX_CONVERSATION_LINES => self.lines.push("…".to_owned()),
                _ => {}
            }
        }
    }

    fn end_opening(&mut self) {
        if !self.is_opening_over {
            self.opening = self.lines.len();
        }
    }

    fn end_message(&mut self) {
        self.lines.truncate(self.opening);
        self.is_opening_over = true;
    }

    fn text(&self) -> String {
        self.lines.join("\n")
    }
}

struct Session {
    stream: BufReader<TcpStream>,
    store: Arc<Store>,
    failed_sends: Arc<FailedSends>,
    sink: Arc<dyn EventSink>,
    /// Set by a login and kept for every message on this connection.
    username: Option<String>,
    envelope: Option<Envelope>,
    conversation: Conversation,
    /// Why the app may be unable to send. Many apps try something else after a
    /// refused command, so this counts only if no message follows.
    refusal: Option<String>,
    /// The app may go on with its login after a refusal, so a line that is no
    /// command can be a password.
    is_login_refused: bool,
}

impl Session {
    async fn run(mut self) -> io::Result<()> {
        let result = self.converse().await;
        let has_recipient = self.envelope.as_ref().is_some_and(|e| !e.to.is_empty());
        if result.is_err() && has_recipient && self.refusal.is_none() {
            let reason = "The app closed the connection before it sent the message.";
            self.refusal = Some(reason.to_owned());
        }
        if let Some(reason) = self.refusal.take() {
            self.fail(reason);
        }
        match result {
            Err(error) if error.kind() == io::ErrorKind::TimedOut => {
                self.reply("421 Closing an idle connection").await
            }
            result => result,
        }
    }

    /// Tells the user about a message that was not kept.
    fn fail(&mut self, reason: String) {
        let conversation = self.conversation.text();
        self.failed_sends
            .add(self.username.clone(), reason, conversation);
        self.conversation.end_message();
        self.refusal = None;
        self.sink.failed_sends_changed();
    }

    async fn refuse(&mut self, reply: &str, reason: &str) -> io::Result<()> {
        self.refusal = Some(reason.to_owned());
        self.reply(reply).await
    }

    async fn converse(&mut self) -> io::Result<()> {
        self.reply("220 Mailwerk ready").await?;
        let start = timeout(IDLE_TIMEOUT, self.stream.fill_buf()).await??;
        if start.first() == Some(&TLS_HANDSHAKE) {
            self.refusal = Some(USES_TLS.to_owned());
            return Ok(());
        }
        loop {
            let line = self.read_line().await?;
            if is_http_request(&line) {
                return Ok(());
            }
            let request = Request::parse(&mut line.iter());
            if request.is_ok() {
                self.is_login_refused = false;
            }
            let command = if self.is_login_refused {
                HIDDEN.to_owned()
            } else {
                without_credentials(&line)
            };
            self.conversation.add("App", &command);
            match request {
                Ok(Request::Quit) => return self.reply("221 Bye").await,
                Ok(request) => self.handle(request).await?,
                Err(ParseError::UnknownCommand) => self.reply("500 Unknown command").await?,
                Err(ParseError::InvalidSenderAddress | ParseError::InvalidRecipientAddress) => {
                    self.handle_unusual_address(&line, &command).await?
                }
                Err(_) => self.refuse_command(&command, "501 Syntax error").await?,
            }
        }
    }

    async fn refuse_command(&mut self, command: &str, reply: &str) -> io::Result<()> {
        let reason = format!("Mailwerk could not read the command \"{command}\".");
        self.refuse(reply, &reason).await
    }

    /// The parser refuses an address such as `root` or `app@[127.0.0.1]`, so it
    /// reads the command with another address in its place.
    async fn handle_unusual_address(&mut self, line: &[u8], command: &str) -> io::Result<()> {
        let Some((address, plain_line)) = replace_address(line) else {
            return self.refuse_command(command, "553 Invalid address").await;
        };
        match Request::parse(&mut plain_line.as_bytes().iter()) {
            Ok(Request::Mail { mut from }) => {
                from.address = address.into();
                self.handle(Request::Mail { from }).await
            }
            Ok(Request::Rcpt { mut to }) => {
                to.address = address.into();
                self.handle(Request::Rcpt { to }).await
            }
            _ => self.refuse_command(command, "501 Syntax error").await,
        }
    }

    async fn handle<T: AsRef<str>>(&mut self, request: Request<T>) -> io::Result<()> {
        match request {
            Request::Ehlo { .. } => {
                self.envelope = None;
                // No STARTTLS here: Symfony Mailer upgrades whenever it is offered.
                self.reply(&format!(
                    "250-Mailwerk\r\n250-8BITMIME\r\n250-SIZE {MAX_MESSAGE_SIZE}\r\n250 AUTH PLAIN LOGIN"
                ))
                .await?;
                self.conversation.end_opening();
                Ok(())
            }
            Request::Helo { .. } => {
                self.envelope = None;
                self.reply("250 Mailwerk").await?;
                self.conversation.end_opening();
                Ok(())
            }
            Request::StartTls => self.refuse(NO_TLS, USES_TLS).await,
            Request::Auth {
                mechanism,
                initial_response,
            } => self.log_in(mechanism, initial_response.as_ref()).await,
            Request::Mail { from } if from.size > MAX_MESSAGE_SIZE => self.refuse_size().await,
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
                None if self.envelope.is_some() => {
                    let reason = "The app sent a message without a recipient.";
                    self.refuse(BAD_SEQUENCE, reason).await
                }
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
            _ => {
                let reason = "The app used a login method that Mailwerk does not offer. Set it to \
                    PLAIN or LOGIN.";
                self.is_login_refused = true;
                return self.refuse(BAD_LOGIN_METHOD, reason).await;
            }
        };
        match username {
            Some(username) => {
                self.username = Some(username);
                self.reply("235 Logged in").await?;
                self.conversation.end_opening();
                Ok(())
            }
            None => {
                let reason =
                    "Mailwerk could not decode the username and password that the app sent.";
                self.is_login_refused = true;
                self.refuse(BAD_CREDENTIALS, reason).await
            }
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
        self.conversation.add("App", HIDDEN);
        Ok(decode(&String::from_utf8_lossy(&line)))
    }

    async fn receive(&mut self, envelope: Envelope) -> io::Result<()> {
        self.reply("354 End with <CRLF>.<CRLF>").await?;
        let raw = match self.read_message().await {
            Ok(Some(raw)) => raw,
            Ok(None) => return self.refuse_size().await,
            Err(error) => {
                self.fail(describe_cut(&error).to_owned());
                return Err(error);
            }
        };
        let size = format!("(message of {} bytes)", raw.len());
        self.conversation.add("App", &size);
        let message = ReceivedMessage {
            username: self.username.clone(),
            envelope_from: envelope.from,
            envelope_to: envelope.to,
            raw,
            conversation: format!("{}\nMailwerk: {STORED}", self.conversation.text()),
        };

        let store = self.store.clone();
        let stored = spawn_blocking(move || store.add(&message)).await?;
        match stored {
            Ok(summary) => {
                self.sink.message_stored(&summary);
                self.conversation.end_message();
                self.refusal = None;
                self.send(STORED).await
            }
            Err(error) => {
                eprintln!("could not store a message: {error}");
                let replied = self.reply("451 Could not store the message").await;
                self.fail(format!("Mailwerk could not store the message: {error}"));
                replied
            }
        }
    }

    async fn refuse_size(&mut self) -> io::Result<()> {
        // The app may be gone already, and the user must still hear of it.
        let replied = self.reply(TOO_LARGE).await;
        self.fail("The message is larger than 25 MB.".to_owned());
        replied
    }

    /// Reads up to the line that holds a single dot. Clients double a dot that
    /// starts a line, so one is removed here. Returns `None` for a message over
    /// the size limit, after reading it to its end so the session can go on.
    async fn read_message(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut raw = Vec::new();
        let mut too_large = false;
        loop {
            if raw.len() > MAX_MESSAGE_SIZE {
                too_large = true;
                // The last two bytes still tell where the next line starts.
                raw.drain(..raw.len() - 2);
            }
            let line = self.read_chunk().await?;
            let at_line_start = raw.is_empty() || raw.ends_with(b"\r\n");
            match line.strip_prefix(b".") {
                Some(b"\r\n") if at_line_start => return Ok((!too_large).then_some(raw)),
                Some(rest) if at_line_start => raw.extend_from_slice(rest),
                _ => raw.extend_from_slice(&line),
            }
        }
    }

    async fn read_line(&mut self) -> io::Result<Vec<u8>> {
        let line = self.read_chunk().await?;
        if line.ends_with(b"\n") {
            Ok(line)
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }

    /// One line with its line ending, or the first part of a very long one. A
    /// closed connection is an error, so a message that was cut off is never
    /// stored.
    async fn read_chunk(&mut self) -> io::Result<Vec<u8>> {
        let mut chunk = Vec::new();
        let mut limited = (&mut self.stream).take(MAX_LINE_LENGTH as u64);
        timeout(IDLE_TIMEOUT, limited.read_until(b'\n', &mut chunk)).await??;
        if chunk.ends_with(b"\n") || chunk.len() == MAX_LINE_LENGTH {
            Ok(chunk)
        } else {
            Err(io::ErrorKind::UnexpectedEof.into())
        }
    }

    async fn reply(&mut self, text: &str) -> io::Result<()> {
        self.conversation.add("Mailwerk", text);
        self.send(text).await
    }

    async fn send(&mut self, text: &str) -> io::Result<()> {
        self.stream
            .write_all(format!("{text}\r\n").as_bytes())
            .await
    }
}

const HIDDEN: &str = "(hidden login)";

/// A command as text. A login can hold the password in the same line.
fn without_credentials(line: &[u8]) -> String {
    let line = String::from_utf8_lossy(line);
    let mut words = line.split_whitespace();
    let is_login = words
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("AUTH"));
    match (words.next(), words.next()) {
        (Some(method), Some(_)) if is_login => format!("AUTH {method} {HIDDEN}"),
        _ => line.trim_end().to_owned(),
    }
}

/// A web page can post to this port, with SMTP commands in the body. Closing the
/// connection at the first line of the request leaves them unread.
fn is_http_request(line: &[u8]) -> bool {
    let line = line.trim_ascii_end();
    line.ends_with(b" HTTP/1.1") || line.ends_with(b" HTTP/1.0")
}

fn describe_cut(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::TimedOut => "The app stopped in the middle of the message.",
        _ => "The app closed the connection before the message was complete.",
    }
}

/// The address of a MAIL or RCPT command, and the command with a plain address
/// instead. `None` for a blank address.
fn replace_address(line: &[u8]) -> Option<(String, String)> {
    let line = String::from_utf8_lossy(line);
    let (command, rest) = line.split_once('<')?;
    let (address, parameters) = rest.split_once('>')?;
    let address = address.trim();
    if address.is_empty() {
        return None;
    }
    let line = format!("{command}<a@example.com>{parameters}");
    Some((address.to_owned(), line))
}

fn decode(response: &str) -> Option<String> {
    let bytes = BASE64.decode(response.trim_end()).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
