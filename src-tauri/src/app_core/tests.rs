//! Every test sends real SMTP over TCP and reads the result through [`Core`].

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    time::{timeout, Instant},
};

use super::{
    checks, html_features, mcp, smtp::MAX_MESSAGE_SIZE, AgentAccess, Appearance, Attachment,
    CheckedLink, Core, CoreError, EventSink, Feature, LinkResult, Message, MessageSummary, Place,
    Resource, ServerState, Settings,
};

const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Recorder {
    messages: Mutex<Vec<MessageSummary>>,
    changes: AtomicUsize,
    server_states: Mutex<Vec<ServerState>>,
    failed_sends: AtomicUsize,
    settings: Mutex<Vec<Settings>>,
}

impl EventSink for Recorder {
    fn message_stored(&self, message: &MessageSummary) {
        self.messages.lock().unwrap().push(message.clone());
    }

    fn messages_changed(&self) {
        self.changes.fetch_add(1, Ordering::Relaxed);
    }

    fn server_state_changed(&self, state: &ServerState) {
        self.server_states.lock().unwrap().push(state.clone());
    }

    fn failed_sends_changed(&self) {
        self.failed_sends.fetch_add(1, Ordering::Relaxed);
    }

    fn settings_changed(&self, settings: &Settings) {
        self.settings.lock().unwrap().push(settings.clone());
    }
}

struct Harness {
    core: Core,
    port: u16,
    agent_port: u16,
    recorder: Arc<Recorder>,
    data_dir: TempDir,
}

impl Harness {
    async fn start() -> Self {
        Self::start_in(tempfile::tempdir().unwrap()).await
    }

    async fn start_in(data_dir: TempDir) -> Self {
        let (port, agent_port) = (free_port(), free_port());
        let recorder = Arc::new(Recorder::default());
        let core = Core::start(data_dir.path(), port, agent_port, recorder.clone())
            .await
            .unwrap();
        assert_eq!(core.server_state(), ServerState::Listening { port });
        Self {
            core,
            port,
            agent_port,
            recorder,
            data_dir,
        }
    }

    async fn restart(self) -> Self {
        drop(self.core);
        Self::start_in(self.data_dir).await
    }

    fn newest(&self) -> Message {
        let id = self.core.list_messages(None).unwrap()[0].id;
        self.core.open_message(id).unwrap().unwrap()
    }

    fn newest_raw(&self) -> Vec<u8> {
        let id = self.core.list_messages(None).unwrap()[0].id;
        self.core.raw_source(id).unwrap().unwrap()
    }

    /// Sends one message to each of `mailboxes`, in order.
    async fn fill(&self, mailboxes: &[&str]) {
        for mailbox in mailboxes {
            let mut client = Client::connect(self.port).await;
            client.login(mailbox, "secret").await;
            client.send(&["a@example.test"], HELLO).await;
        }
    }

    fn unread(&self) -> Vec<(String, u32)> {
        let mailboxes = self.core.list_mailboxes().unwrap();
        let counts = mailboxes.into_iter().map(|m| (m.name, m.unread));
        counts.collect()
    }

    fn mailbox_id(&self, name: &str) -> i64 {
        let mailboxes = self.core.list_mailboxes().unwrap();
        mailboxes.iter().find(|m| m.name == name).unwrap().id
    }

    fn database(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data_dir.path().join("mail.db")).unwrap()
    }

    fn set_message_limit(&self, message_limit: u32) -> Result<(), CoreError> {
        self.core.update_settings(&Settings {
            message_limit,
            ..self.core.settings().unwrap()
        })
    }

    fn message_ids(&self, mailbox: &str) -> Vec<i64> {
        let messages = self.core.list_messages(None).unwrap();
        let in_mailbox = messages.iter().filter(|m| m.mailbox == mailbox);
        in_mailbox.map(|message| message.id).collect()
    }

    fn break_storage(&self) {
        let sql = "DROP TABLE message_sources";
        self.database().execute_batch(sql).unwrap();
    }

    /// Waits for `count` failed sends, because the server may notice one only
    /// after the client has gone. Returns their reasons, oldest first.
    async fn failed_sends(&self, count: usize) -> Vec<String> {
        let wait = async {
            while self.core.failed_sends().len() < count {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        let _ = timeout(REPLY_TIMEOUT, wait).await;
        let failed = self.core.failed_sends().into_iter().rev();
        failed.map(|failed| failed.reason).collect()
    }

    fn changes(&self) -> usize {
        self.recorder.changes.load(Ordering::Relaxed)
    }

    fn preview(&self) -> Resource {
        let id = self.core.list_messages(None).unwrap()[0].id;
        self.core.preview_document(id).unwrap().unwrap()
    }

    fn mailboxes(&self) -> Vec<String> {
        let messages = self.core.list_messages(None).unwrap();
        messages
            .into_iter()
            .map(|message| message.mailbox)
            .collect()
    }
}

struct Client(BufReader<TcpStream>);

impl Client {
    async fn connect(port: u16) -> Self {
        let stream = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let mut client = Self(BufReader::new(stream));
        assert_eq!(client.reply().await, "220 Mailwerk ready\r\n");
        client.expect("EHLO [127.0.0.1]", "250").await;
        client
    }

    async fn reply(&mut self) -> String {
        let mut reply = String::new();
        loop {
            let start = reply.len();
            timeout(REPLY_TIMEOUT, self.0.read_line(&mut reply))
                .await
                .expect("the server did not reply")
                .unwrap();
            if reply.as_bytes()[start + 3] == b' ' {
                return reply;
            }
        }
    }

    async fn expect(&mut self, line: &str, code: &str) -> String {
        let bytes = format!("{line}\r\n");
        self.0.write_all(bytes.as_bytes()).await.unwrap();
        let reply = self.reply().await;
        assert!(reply.starts_with(code), "{line:?} got {reply:?}");
        reply
    }

    async fn login(&mut self, username: &str, password: &str) {
        self.expect("AUTH LOGIN", "334").await;
        self.expect(&BASE64.encode(username), "334").await;
        self.expect(&BASE64.encode(password), "235").await;
    }

    /// `data` must already have its leading dots doubled.
    async fn send(&mut self, recipients: &[&str], data: &str) {
        self.start_data(recipients).await;
        self.expect(&format!("{data}."), "250").await;
    }

    async fn write(&mut self, bytes: &[u8]) {
        self.0.write_all(bytes).await.unwrap();
    }

    async fn start_data(&mut self, recipients: &[&str]) {
        self.expect("MAIL FROM:<app@example.test>", "250").await;
        for recipient in recipients {
            self.expect(&format!("RCPT TO:<{recipient}>"), "250").await;
        }
        self.expect("DATA", "354").await;
    }
}

/// macOS may offer a port that another app holds on all interfaces, so this
/// skips ports that answer.
fn free_port() -> u16 {
    loop {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        // Windows takes two seconds to refuse. An open port answers at once.
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        let answer = std::net::TcpStream::connect_timeout(&address, Duration::from_millis(250));
        if answer.is_err() {
            return port;
        }
    }
}

/// Holds a port on all interfaces, not only on loopback. On Windows, `[::]`
/// leaves out IPv4.
fn hold_port() -> (std::net::TcpListener, u16) {
    let address = if cfg!(windows) { "0.0.0.0:0" } else { "[::]:0" };
    let listener = std::net::TcpListener::bind(address).unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// Call this before using a port again. A dropped core closes its port on the
/// runtime's next turn, and the `lsof` that another test starts can hold a copy
/// of this process's sockets for a moment.
async fn wait_until_closed(port: u16) {
    timeout(REPLY_TIMEOUT, async {
        while TcpStream::connect(("127.0.0.1", port)).await.is_ok() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("the port is still open");
}

/// The test process holds the port, so the core must name it.
fn assert_taken(state: &ServerState, expected_port: u16) {
    let ServerState::PortTaken { port, app } = state else {
        panic!("expected a taken port, got {state:?}");
    };
    assert_eq!(*port, expected_port);
    assert!(app.as_deref().unwrap().starts_with("mailwerk_lib"));
}

const HELLO: &str = "Subject: Hello\r\n\r\nHi\r\n";

#[tokio::test]
async fn login_chooses_the_mailbox_whatever_the_password() {
    let harness = Harness::start().await;
    let plain = |password: &str| BASE64.encode(format!("SHOP\0SHOP\0{password}"));

    for password in ["secret", ""] {
        let mut client = Client::connect(harness.port).await;
        client.login("BLOG", password).await;
        client.send(&["a@example.test"], HELLO).await;

        let mut client = Client::connect(harness.port).await;
        let command = format!("AUTH PLAIN {}", plain(password));
        client.expect(&command, "235").await;
        client.send(&["a@example.test"], HELLO).await;

        let mut client = Client::connect(harness.port).await;
        client.expect("AUTH PLAIN", "334").await;
        client.expect(&plain(password), "235").await;
        client.send(&["a@example.test"], HELLO).await;
    }

    let one_round = ["SHOP", "SHOP", "BLOG"];
    assert_eq!(harness.mailboxes(), [one_round, one_round].concat());
}

#[tokio::test]
async fn mailbox_names_ignore_case_and_outer_spaces() {
    let harness = Harness::start().await;

    for username in ["Blog", "BLOG", " blog "] {
        let mut client = Client::connect(harness.port).await;
        client.login(username, "").await;
        client.send(&["a@example.test"], HELLO).await;
    }

    assert_eq!(harness.mailboxes(), ["Blog"; 3]);
}

#[tokio::test]
async fn mail_without_a_username_has_its_own_mailbox() {
    let harness = Harness::start().await;

    let mut client = Client::connect(harness.port).await;
    client.login("NO PROJECT", "").await;
    client.send(&["a@example.test"], HELLO).await;

    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], HELLO).await;

    let mut client = Client::connect(harness.port).await;
    client.login("  ", "secret").await;
    client.send(&["a@example.test"], HELLO).await;

    assert_eq!(harness.mailboxes(), ["No project"; 3]);

    // Mail stored when this mailbox had its old name.
    let old_version = "
        UPDATE mailboxes SET name = 'Unsorted', name_key = 'unsorted';
        ALTER TABLE messages DROP COLUMN conversation;
        DELETE FROM schema_migrations WHERE version >= 6;";
    harness.database().execute_batch(old_version).unwrap();
    let harness = harness.restart().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], HELLO).await;
    assert_eq!(harness.mailboxes(), ["No project"; 4]);
    let oldest = harness.message_ids("No project")[3];
    let oldest = harness.core.open_message(oldest).unwrap().unwrap();
    assert_eq!(oldest.conversation, None);
}

#[tokio::test]
async fn a_web_page_cannot_send_mail() {
    let harness = Harness::start().await;
    let commands = "EHLO app\r\nMAIL FROM:<a@example.test>\r\nRCPT TO:<b@example.test>\r\n\
                    DATA\r\nSubject: Fake\r\n\r\nHi\r\n.\r\nQUIT\r\n";

    for request in ["POST / HTTP/1.1", "GET / HTTP/1.0"] {
        let address = ("127.0.0.1", harness.port);
        let mut page = TcpStream::connect(address).await.unwrap();
        let request = format!("{request}\r\nHost: 127.0.0.1\r\n\r\n{commands}");
        page.write_all(request.as_bytes()).await.unwrap();
        // An error is fine too: the server may close with commands unread.
        let mut replies = Vec::new();
        let read = page.read_to_end(&mut replies);
        let _ = timeout(REPLY_TIMEOUT, read).await.expect("still open");
    }

    assert_eq!(harness.core.list_messages(None).unwrap(), []);
    assert_eq!(harness.core.failed_sends(), []);
}

#[tokio::test]
async fn refuses_a_database_from_a_newer_version() {
    let harness = Harness::start().await;
    let newer = "INSERT INTO schema_migrations (version) VALUES (99)";
    harness.database().execute_batch(newer).unwrap();
    let Harness { core, data_dir, .. } = harness;
    drop(core);

    let recorder = Arc::new(Recorder::default());
    let result = Core::start(data_dir.path(), free_port(), free_port(), recorder).await;

    assert!(matches!(result, Err(CoreError::NewerDatabase)));
}

#[tokio::test]
async fn offers_login_but_not_tls() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let capabilities = client.expect("EHLO app", "250").await;

    assert!(capabilities.contains("AUTH PLAIN LOGIN"));
    assert!(!capabilities.contains("STARTTLS"));
}

#[tokio::test]
async fn keeps_the_exact_bytes_and_every_envelope_recipient() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let sent = "From: Shop <shop@example.test>\r\nTo: a@example.test\r\n\
                Subject: =?utf-8?Q?Caf=C3=A9?=\r\n\r\n..one dot\r\n...two dots\r\n\r\nend\r\n";
    client
        .send(&["a@example.test", "hidden@example.test"], sent)
        .await;

    let message = harness.newest();
    let expected = sent.replace("\r\n..", "\r\n.");
    assert_eq!(String::from_utf8(harness.newest_raw()).unwrap(), expected);
    assert_eq!(message.envelope_from, "app@example.test");
    assert_eq!(
        message.summary.recipients,
        ["a@example.test", "hidden@example.test"]
    );
    assert_eq!(message.summary.sender, "Shop <shop@example.test>");
    assert_eq!(message.summary.subject.as_deref(), Some("Café"));
}

#[tokio::test]
async fn an_empty_message_ends_at_the_first_dot() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    client.send(&["a@example.test"], "").await;

    let message = harness.newest();
    assert!(harness.newest_raw().is_empty());
    assert_eq!(message.summary.sender, "app@example.test");
    assert_eq!(message.summary.subject, None);
}

#[tokio::test]
async fn reports_each_stored_message() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    client.send(&["a@example.test"], HELLO).await;
    client.send(&["b@example.test"], HELLO).await;

    let mut reported = harness.recorder.messages.lock().unwrap().clone();
    reported.reverse();
    assert_eq!(reported.len(), 2);
    assert_eq!(reported, harness.core.list_messages(None).unwrap());
}

#[tokio::test]
async fn messages_survive_a_restart() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.login("BLOG", "").await;
    client.send(&["a@example.test"], HELLO).await;
    let before = harness.newest();

    let harness = harness.restart().await;

    assert_eq!(harness.newest(), before);
}

#[tokio::test]
async fn refuses_a_port_held_on_all_interfaces() {
    let (_other_app, port) = hold_port();
    let data_dir = tempfile::tempdir().unwrap();

    let core = Core::start(
        data_dir.path(),
        port,
        free_port(),
        Arc::new(Recorder::default()),
    )
    .await
    .unwrap();

    assert_taken(&core.server_state(), port);
}

#[tokio::test]
async fn refuses_a_message_over_the_size_limit() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let capabilities = client.expect("EHLO app", "250").await;
    assert!(capabilities.contains(&format!("SIZE {MAX_MESSAGE_SIZE}\r\n")));
    let declared = format!("MAIL FROM:<app@example.test> SIZE={}", MAX_MESSAGE_SIZE + 1);
    client.expect(&declared, "552").await;

    client.start_data(&["a@example.test"]).await;
    let line = format!("{}\r\n", "x".repeat(998));
    let body = line.repeat(MAX_MESSAGE_SIZE / line.len() + 1);
    client.expect(&format!("{body}."), "552").await;
    assert_eq!(harness.core.list_messages(None).unwrap(), []);

    client.send(&["a@example.test"], HELLO).await;
    assert_eq!(harness.core.list_messages(None).unwrap().len(), 1);
}

#[tokio::test]
async fn keeps_a_message_with_one_very_long_line() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let sent = format!("Subject: Long\r\n\r\n{}\r\nend\r\n", ".x".repeat(200_000));
    client
        .send(&["a@example.test"], &sent.replace("\r\n.", "\r\n.."))
        .await;

    assert!(harness.newest_raw() == sent.as_bytes());
}

#[tokio::test]
async fn reports_a_storage_failure_to_the_sender() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    harness.break_storage();

    client.start_data(&["a@example.test"]).await;
    client.expect(&format!("{HELLO}."), "451").await;

    let reasons = harness.failed_sends(1).await;
    assert!(reasons[0].starts_with("Mailwerk could not store the message: "));

    assert_eq!(harness.recorder.messages.lock().unwrap().len(), 0);
    assert_eq!(harness.core.list_messages(None).unwrap(), []);
}

#[tokio::test]
async fn closes_an_idle_connection_after_five_minutes() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    tokio::time::pause();
    let start = Instant::now();
    let mut rest = String::new();
    client.0.read_to_string(&mut rest).await.unwrap();

    assert!(rest.starts_with("421"), "{rest:?}");
    // The server started waiting a few real milliseconds before `start`.
    assert_eq!(start.elapsed().as_secs_f64().round(), 5.0 * 60.0);
}

#[tokio::test]
async fn a_silent_or_broken_client_does_not_affect_others() {
    let harness = Harness::start().await;
    let _silent = Client::connect(harness.port).await;
    let mut broken = Client::connect(harness.port).await;
    broken.start_data(&["a@example.test"]).await;
    broken.write(b"Subject: Cut off\r\n\r\nHal").await;
    drop(broken);

    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], HELLO).await;

    let messages = harness.core.list_messages(None).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].subject.as_deref(), Some("Hello"));
}

#[tokio::test]
async fn keeps_malformed_mail() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let sent = b"\xff\x00 not a header\r\nContent-Type: multipart/mixed\r\n\r\n--\xfe\r\n";
    client.start_data(&["a@example.test"]).await;
    client.write(sent).await;
    client.expect(".", "250").await;

    let message = harness.newest();
    assert_eq!(harness.newest_raw(), sent);
    assert_eq!(message.summary.sender, "app@example.test");
}

#[tokio::test]
async fn keeps_addresses_without_a_domain() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    client.expect("MAIL FROM:<root> SIZE=100", "250").await;
    client.expect("RCPT TO:<app@[127.0.0.1]>", "250").await;
    client.expect("RCPT TO:<ops>", "250").await;
    client.expect("DATA", "354").await;
    client.expect(&format!("{HELLO}."), "250").await;

    let message = harness.newest();
    assert_eq!(message.envelope_from, "root");
    assert_eq!(message.summary.recipients, ["app@[127.0.0.1]", "ops"]);

    let too_large = MAX_MESSAGE_SIZE + 1;
    let command = format!("MAIL FROM:<root> SIZE={too_large}");
    client.expect(&command, "552").await;
}

#[tokio::test]
async fn reset_clears_the_current_message_and_keeps_the_login() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.login("BLOG", "").await;
    client.expect("MAIL FROM:<old@example.test>", "250").await;
    client.expect("RCPT TO:<old@example.test>", "250").await;

    client.expect("RSET", "250").await;
    client.expect("DATA", "503").await;
    client.send(&["new@example.test"], HELLO).await;

    let message = harness.newest();
    assert_eq!(message.summary.recipients, ["new@example.test"]);
    assert_eq!(message.summary.mailbox, "BLOG");
}

#[tokio::test]
async fn moves_to_another_port_and_remembers_it() {
    let harness = Harness::start().await;
    let new_port = free_port();
    let listening = ServerState::Listening { port: new_port };

    let state = harness.core.change_port(new_port).await.unwrap();

    assert_eq!(state, listening);
    assert_eq!(
        *harness.recorder.server_states.lock().unwrap(),
        std::slice::from_ref(&listening)
    );
    assert!(TcpStream::connect(("127.0.0.1", harness.port))
        .await
        .is_err());
    let mut client = Client::connect(new_port).await;
    client.send(&["a@example.test"], HELLO).await;
    assert_eq!(harness.core.list_messages(None).unwrap().len(), 1);

    let Harness { core, data_dir, .. } = harness;
    drop((client, core));
    wait_until_closed(new_port).await;
    let core = Core::start(
        data_dir.path(),
        free_port(),
        free_port(),
        Arc::new(Recorder::default()),
    )
    .await
    .unwrap();
    assert_eq!(core.server_state(), listening);
}

#[tokio::test]
async fn keeps_the_old_port_when_the_new_one_is_unusable() {
    let harness = Harness::start().await;
    let (_other_app, taken) = hold_port();

    assert_taken(&harness.core.change_port(taken).await.unwrap(), taken);
    assert!(harness.core.change_port(80).await.is_err());

    let port = harness.port;
    assert_eq!(harness.core.server_state(), ServerState::Listening { port });
    let mut client = Client::connect(port).await;
    client.send(&["a@example.test"], HELLO).await;
}

#[tokio::test]
async fn retries_a_port_after_the_other_app_quits() {
    let (other_app, port) = hold_port();
    let data_dir = tempfile::tempdir().unwrap();
    let core = Core::start(
        data_dir.path(),
        port,
        free_port(),
        Arc::new(Recorder::default()),
    )
    .await
    .unwrap();
    assert_taken(&core.change_port(port).await.unwrap(), port);

    drop(other_app);
    wait_until_closed(port).await;
    let state = core.change_port(port).await.unwrap();

    assert_eq!(state, ServerState::Listening { port });
    Client::connect(port).await;
}

#[tokio::test]
async fn lists_mailboxes_by_name_and_their_own_messages() {
    let harness = Harness::start().await;
    for (username, subject) in [("SHOP", "One"), ("blog", "Two"), ("SHOP", "Three")] {
        let mut client = Client::connect(harness.port).await;
        client.login(username, "").await;
        let data = format!("Subject: {subject}\r\n\r\nHi\r\n");
        client.send(&["a@example.test"], &data).await;
    }

    let mailboxes = harness.core.list_mailboxes().unwrap();
    let names: Vec<_> = mailboxes.iter().map(|mailbox| &mailbox.name).collect();
    assert_eq!(names, ["blog", "SHOP"]);

    let subjects = |mailbox_id| -> Vec<_> {
        let messages = harness.core.list_messages(mailbox_id).unwrap();
        messages.into_iter().map(|m| m.subject.unwrap()).collect()
    };
    assert_eq!(subjects(Some(mailboxes[0].id)), ["Two"]);
    assert_eq!(subjects(Some(mailboxes[1].id)), ["Three", "One"]);
    assert_eq!(subjects(None), ["Three", "Two", "One"]);
}

#[tokio::test]
async fn decodes_text_and_html_in_any_charset() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let sent = "Content-Type: multipart/alternative; boundary=b\r\n\r\n\
                --b\r\nContent-Type: text/plain; charset=iso-8859-1\r\n\
                Content-Transfer-Encoding: quoted-printable\r\n\r\nCaf=E9 =\r\nbar\r\n\
                --b\r\nContent-Type: text/html; charset=gb18030\r\n\
                Content-Transfer-Encoding: base64\r\n\r\nPHA+xOO6wzwvcD4=\r\n--b--\r\n";

    client.send(&["a@example.test"], sent).await;

    let message = harness.newest();
    assert_eq!(message.text.as_deref(), Some("Café bar"));
    assert_eq!(message.html.as_deref(), Some("<p>你好</p>"));
    assert_eq!(message.size, sent.len());
}

#[tokio::test]
async fn offers_only_the_bodies_the_app_sent() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    let html = "Content-Type: text/html\r\n\r\n<p>Hi</p>\r\n";
    client.send(&["a@example.test"], html).await;
    let message = harness.newest();
    assert_eq!(message.text, None);
    assert_eq!(message.html.as_deref(), Some("<p>Hi</p>\r\n"));

    client.send(&["a@example.test"], HELLO).await;
    let message = harness.newest();
    assert_eq!(message.text.as_deref(), Some("Hi\r\n"));
    assert_eq!(message.html, None);

    let empty_html = "Content-Type: text/html\r\n\r\n\r\n";
    client.send(&["a@example.test"], empty_html).await;
    assert_eq!(harness.newest().html, None);
}

#[tokio::test]
async fn lists_every_header_in_order() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let sent = "X-Tag: one\r\nMessage-ID: <1@example.test>\r\nx-tag: two\r\n\
                Subject: A long\r\n subject\r\n\r\nHi\r\n";

    client.send(&["a@example.test"], sent).await;

    let message = harness.newest();
    let headers: Vec<_> = message
        .headers
        .iter()
        .map(|header| (header.name.as_str(), header.value.as_str()))
        .collect();
    let expected = [
        ("X-Tag", "one"),
        ("Message-ID", "<1@example.test>"),
        ("x-tag", "two"),
        ("Subject", "A long subject"),
    ];
    assert_eq!(headers, expected);
    assert_eq!(message.message_id.as_deref(), Some("1@example.test"));
}

#[tokio::test]
async fn marks_recipients_the_headers_do_not_name() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let sent = "To: Ann <Ann@Example.test>\r\nCc: bob@example.test\r\n\r\nHi\r\n";

    let recipients = ["ann@example.test", "bob@example.test", "cy@example.test"];
    client.send(&recipients, sent).await;

    let message = harness.newest();
    assert_eq!(message.summary.recipients, recipients);
    assert_eq!(message.hidden_recipients, ["cy@example.test"]);
}

#[tokio::test]
async fn reads_the_people_and_the_date_from_the_headers() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let sent = "To: Ann <ann@example.test>, bob@example.test\r\nCc: Cy <cy@example.test>\r\n\
        Reply-To: =?utf-8?Q?Caf=C3=A9?= <help@example.test>\r\n\
        Date: Tue, 01 Dec 2026 10:00:00 +0800\r\n\
        List-Unsubscribe: <mailto:out@example.test>,\r\n <https://example.test/out>\r\n\r\n\
        See https://example.test/news\r\n";

    client.send(&["ann@example.test"], sent).await;

    let message = harness.newest();
    assert_eq!(message.to, ["Ann <ann@example.test>", "bob@example.test"]);
    assert_eq!(message.cc, ["Cy <cy@example.test>"]);
    assert_eq!(message.reply_to, ["Café <help@example.test>"]);
    let sent_at = message.sent_at.as_deref();
    assert_eq!(sent_at, Some("2026-12-01T10:00:00+08:00"));
    assert_eq!(links(&message), [("", "https://example.test/news")]);
    let unsubscribe = ["mailto:out@example.test", "https://example.test/out"];
    assert_eq!(message.unsubscribe_links, unsubscribe);
}

#[tokio::test]
async fn keeps_the_conversation_of_each_message_without_the_login() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.login("BLOG", "secret").await;
    client.send(&["first@example.test"], HELLO).await;
    client.send(&["second@example.test"], HELLO).await;

    let expected = format!(
        "Mailwerk: 220 Mailwerk ready\n\
         App: EHLO [127.0.0.1]\n\
         Mailwerk: 250-Mailwerk\n\
         Mailwerk: 250-8BITMIME\n\
         Mailwerk: 250-SIZE {MAX_MESSAGE_SIZE}\n\
         Mailwerk: 250 AUTH PLAIN LOGIN\n\
         App: AUTH LOGIN\n\
         Mailwerk: 334 VXNlcm5hbWU6\n\
         App: (hidden login)\n\
         Mailwerk: 334 UGFzc3dvcmQ6\n\
         App: (hidden login)\n\
         Mailwerk: 235 Logged in\n\
         App: MAIL FROM:<app@example.test>\n\
         Mailwerk: 250 OK\n\
         App: RCPT TO:<second@example.test>\n\
         Mailwerk: 250 OK\n\
         App: DATA\n\
         Mailwerk: 354 End with <CRLF>.<CRLF>\n\
         App: (message of {} bytes)\n\
         Mailwerk: 250 Stored",
        HELLO.len()
    );
    assert_eq!(harness.newest().conversation, Some(expected));

    let mut client = Client::connect(harness.port).await;
    let credentials = BASE64.encode("\0BLOG\0secret");
    let command = format!("AUTH PLAIN {credentials}");
    client.expect(&command, "235").await;
    client.send(&["a@example.test"], HELLO).await;
    let conversation = harness.newest().conversation.unwrap();
    assert!(conversation.contains("App: AUTH PLAIN (hidden login)\n"));
    assert!(!conversation.contains(&credentials));
}

#[tokio::test]
async fn reports_mail_that_an_app_could_not_send() {
    let harness = Harness::start().await;
    let uses_tls = "The app asked for an encrypted connection, which Mailwerk does not offer. \
        Turn off TLS and SSL in the app's mail settings.";
    let mut expected = Vec::new();

    let mut tls = TcpStream::connect(("127.0.0.1", harness.port))
        .await
        .unwrap();
    tls.write_all(&[0x16, 0x03, 0x01, 0x02, 0x00])
        .await
        .unwrap();
    expected.push(uses_tls);
    assert_eq!(harness.failed_sends(1).await, expected);

    let mut client = Client::connect(harness.port).await;
    client.expect("STARTTLS", "502").await;
    client.expect("QUIT", "221").await;
    expected.push(uses_tls);
    assert_eq!(harness.failed_sends(2).await, expected);

    let mut client = Client::connect(harness.port).await;
    client.expect("AUTH PLAIN not-base64!", "501").await;
    drop(client);
    expected.push("Mailwerk could not decode the username and password that the app sent.");
    assert_eq!(harness.failed_sends(3).await, expected);

    let mut client = Client::connect(harness.port).await;
    client.expect("MAIL FROM:<app@example.test>", "250").await;
    client.expect("DATA", "503").await;
    drop(client);
    expected.push("The app sent a message without a recipient.");
    assert_eq!(harness.failed_sends(4).await, expected);

    let mut client = Client::connect(harness.port).await;
    let declared = format!("MAIL FROM:<app@example.test> SIZE={}", MAX_MESSAGE_SIZE + 1);
    client.expect(&declared, "552").await;
    // Reported even though the app goes on to send another message.
    client.send(&["a@example.test"], HELLO).await;
    let conversation = harness.newest().conversation.unwrap();
    assert!(!conversation.contains("SIZE=26214401"));
    expected.push("The message is larger than 25 MB.");
    assert_eq!(harness.failed_sends(5).await, expected);

    let mut client = Client::connect(harness.port).await;
    client.login("BLOG", "").await;
    client.start_data(&["a@example.test"]).await;
    client.write(b"Subject: Cut off\r\n\r\nHal").await;
    drop(client);
    expected.push("The app closed the connection before the message was complete.");
    assert_eq!(harness.failed_sends(6).await, expected);
    let newest = &harness.core.failed_sends()[0];
    assert_eq!(newest.username.as_deref(), Some("BLOG"));
    assert!(newest
        .conversation
        .contains("App: RCPT TO:<a@example.test>"));

    let mut client = Client::connect(harness.port).await;
    client.expect("MAIL FROM:<app@example.test>", "250").await;
    client.expect("RCPT TO:<a@example.test>", "250").await;
    drop(client);
    expected.push("The app closed the connection before it sent the message.");
    assert_eq!(harness.failed_sends(7).await, expected);

    assert_eq!(harness.recorder.failed_sends.load(Ordering::Relaxed), 7);
    harness.core.clear_failed_sends();
    assert_eq!(harness.core.failed_sends(), []);
}

#[tokio::test]
async fn hides_a_password_sent_after_a_refused_username() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let password = BASE64.encode("hunter2");

    client.expect("AUTH LOGIN", "334").await;
    client.expect("not-base64!", "501").await;
    client.expect(&password, "500").await;
    client.send(&["a@example.test"], HELLO).await;

    let conversation = harness.newest().conversation.unwrap();
    assert!(!conversation.contains(&password), "{conversation}");
    assert!(conversation.contains("App: MAIL FROM:<app@example.test>"));
}

#[tokio::test]
async fn keeps_a_limited_number_of_failed_sends_and_lines() {
    let harness = Harness::start().await;
    for _ in 0..25 {
        let mut client = Client::connect(harness.port).await;
        client.expect("STARTTLS", "502").await;
        client.expect("QUIT", "221").await;
    }
    harness.failed_sends(20).await;
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(harness.core.failed_sends().len(), 20);

    let mut client = Client::connect(harness.port).await;
    let recipients = vec!["a@example.test"; 400];
    client.send(&recipients, HELLO).await;
    let conversation = harness.newest().conversation.unwrap();
    // 500 lines, the "…", and the last reply.
    assert_eq!(conversation.lines().count(), 502);
    let long = format!("{}@example.test", "a".repeat(2_000));
    client.send(&[&long], HELLO).await;
    let conversation = harness.newest().conversation.unwrap();
    assert!(conversation.lines().all(|line| line.len() < 520));

    // An app that greets again before each message.
    for _ in 0..150 {
        client.expect("EHLO app", "250").await;
        client.send(&["last@example.test"], HELLO).await;
    }
    let conversation = harness.newest().conversation.unwrap();
    assert!(conversation.contains("RCPT TO:<last@example.test>"));
}

/// Each connection ends before the next check, because the server reports some
/// failures only then.
#[tokio::test]
async fn reports_no_failure_when_nothing_was_lost() {
    let harness = Harness::start().await;

    let probe = TcpStream::connect(("127.0.0.1", harness.port))
        .await
        .unwrap();
    drop(probe);
    let mut client = Client::connect(harness.port).await;
    client.expect("VRFY someone", "502").await;
    client.expect("PING someone", "500").await;
    // Checks an address without sending to it.
    client.expect("MAIL FROM:<app@example.test>", "250").await;
    client.expect("RCPT TO:<a@example.test>", "250").await;
    client.expect("QUIT", "221").await;
    // An app that sends anyway after its login is refused.
    let mut client = Client::connect(harness.port).await;
    client.expect("AUTH PLAIN not-base64!", "501").await;
    client.send(&["a@example.test"], HELLO).await;
    client.expect("QUIT", "221").await;

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(harness.core.failed_sends(), []);
}

const EMBEDDED: &str = "Content-Type: multipart/related; boundary=b\r\n\r\n\
    --b\r\nContent-Type: text/html\r\n\r\n\
    <img src=\"cid:logo\"><img src=\"cid:logo2@app\"><img src='cid:logo2%40app'>\r\n\
    --b\r\nContent-Type: image/png\r\nContent-ID: <logo>\r\n\
    Content-Transfer-Encoding: base64\r\n\r\nAAEC\r\n\
    --b\r\nContent-Type: image/gif\r\nContent-ID: <logo2@app>\r\n\r\nGIF\r\n\
    --b\r\nContent-Type: application/pdf\r\n\
    Content-Disposition: attachment; filename=a.pdf\r\n\r\nPDF\r\n--b--\r\n";

#[tokio::test]
async fn preview_shows_embedded_images() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], EMBEDDED).await;
    let id = harness.newest().summary.id;

    let html = String::from_utf8(harness.preview().body).unwrap();
    assert!(html.contains(r#"<img src="part/2"><img src="part/3"><img src='part/3'>"#));
    let logo = harness.core.preview_part(id, 2).unwrap().unwrap();
    assert_eq!(logo.content_type, "image/png");
    assert_eq!(logo.body, [0, 1, 2]);
}

#[tokio::test]
async fn preview_follows_the_frame_only_for_an_email_with_light_and_dark_styles() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let cases = [
        (r#"<meta name="color-scheme" content="light dark">"#, true),
        (r#"<META content="dark light" name="Color-Scheme">"#, true),
        ("<style>:root { color-scheme: light dark }</style>", true),
        ("<p>No styles</p>", false),
        (r#"<meta name="color-scheme" content="light">"#, false),
        (r#"<meta name="color-scheme" content="dark">"#, false),
        (
            "<style>@media (prefers-color-scheme: dark) { .light { color: red } }</style>",
            false,
        ),
    ];
    for (html, follows) in cases {
        let message = format!("Content-Type: text/html\r\n\r\n{html}\r\n");
        client.send(&["a@example.test"], &message).await;

        let preview = String::from_utf8(harness.preview().body).unwrap();

        assert!(preview.starts_with(html), "{preview}");
        let overrides = preview.contains(":root{color-scheme:dark!important}");
        assert_eq!(overrides, follows, "{html}");
    }
}

#[tokio::test]
async fn preview_has_no_link_tags_when_remote_content_is_off() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let html = "<p>É</p><link rel=preconnect href=//a.test><LINK rel=preconnect href=//b.test>é";
    let message = format!("Content-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n");
    client.send(&["a@example.test"], &message).await;
    let preview = || String::from_utf8(harness.preview().body).unwrap();
    assert_eq!(preview().trim_end(), html);

    let settings = Settings {
        remote_content: false,
        ..harness.core.settings().unwrap()
    };
    harness.core.update_settings(&settings).unwrap();

    let without_links = html.replace("<link", "<meta").replace("<LINK", "<meta");
    assert_eq!(preview().trim_end(), without_links);
}

#[tokio::test]
async fn preview_refuses_parts_that_are_not_embedded_in_the_message() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], EMBEDDED).await;
    let with_images = harness.newest().summary.id;
    client.send(&["a@example.test"], HELLO).await;
    let without_images = harness.newest().summary.id;

    let part = |id, index| harness.core.preview_part(id, index).unwrap();
    assert!(part(with_images, 2).is_some());
    assert_eq!(part(with_images, 1), None, "the HTML body");
    assert_eq!(part(with_images, 4), None, "an ordinary attachment");
    assert_eq!(part(with_images, 5), None, "no such part");
    assert_eq!(part(without_images, 2), None, "another message's part");
    assert_eq!(part(without_images + 1, 2), None, "no such message");
    let document = harness.core.preview_document(without_images).unwrap();
    assert_eq!(document, None, "no HTML");
}

#[tokio::test]
async fn preview_policy_follows_the_remote_content_setting() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], EMBEDDED).await;
    let always_blocks = |policy: &str| {
        policy.starts_with("default-src 'none';")
            && policy.contains("form-action 'none'")
            && policy.contains("base-uri 'none'")
            && !policy.contains("script-src")
            && !policy.contains("frame-src")
    };

    let policy = harness.preview().policy;
    assert!(always_blocks(&policy), "{policy}");
    assert_eq!(policy.matches("https: http:").count(), 3, "{policy}");

    let settings = Settings {
        remote_content: false,
        appearance: Appearance::Light,
        free_memory_on_close: true,
        ..harness.core.settings().unwrap()
    };
    harness.core.update_settings(&settings).unwrap();
    let policy = harness.preview().policy;
    assert!(always_blocks(&policy), "{policy}");
    let mut sources = policy.split([' ', ';']);
    assert!(
        !sources.any(|source| ["https:", "http:"].contains(&source)),
        "{policy}"
    );
    assert_eq!(
        *harness.recorder.settings.lock().unwrap(),
        std::slice::from_ref(&settings)
    );
    let harness = harness.restart().await;
    assert_eq!(harness.core.settings().unwrap(), settings);
}

#[tokio::test]
async fn counts_unread_messages_per_mailbox() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "shop", "blog"]).await;
    let counts = |blog, shop| vec![("blog".to_owned(), blog), ("shop".to_owned(), shop)];
    assert_eq!(harness.unread(), counts(1, 2));

    let messages = harness.core.list_messages(None).unwrap();
    assert!(messages.iter().all(|message| !message.is_read));
    let first_in_shop = messages[2].id;
    harness.core.set_read(first_in_shop, true).unwrap();
    assert_eq!(harness.unread(), counts(1, 1));
    assert_eq!(harness.changes(), 1);

    harness.core.set_read(first_in_shop, true).unwrap();
    assert_eq!(harness.changes(), 1, "nothing changed the second time");

    let harness = harness.restart().await;
    assert_eq!(harness.unread(), counts(1, 1));
    let messages = harness.core.list_messages(None).unwrap();
    let read: Vec<_> = messages.iter().map(|message| message.is_read).collect();
    assert_eq!(read, [false, false, true]);

    harness.core.set_read(first_in_shop, false).unwrap();
    assert_eq!(harness.unread(), counts(1, 2));
    assert_eq!(harness.changes(), 1);
}

#[tokio::test]
async fn marks_one_mailbox_or_all_mail_as_read() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "shop", "blog"]).await;
    let shop = harness.mailbox_id("shop");

    harness.core.mark_all_read(Some(shop)).unwrap();
    assert_eq!(harness.unread(), [("blog".into(), 1), ("shop".into(), 0)]);

    harness.core.mark_all_read(None).unwrap();
    assert_eq!(harness.unread(), [("blog".into(), 0), ("shop".into(), 0)]);
    assert_eq!(harness.changes(), 2);
}

/// Has the words `invoice`, `shop`, `buyer`, `booking`, and `café`.
const SEARCHABLE: &str = "Subject: Invoice 42 \"final\"\r\nFrom: Shop <shop@example.test>\r\n\
    Content-Type: text/html; charset=utf-8\r\n\r\n\
    <style>.hidden{}</style><p class=\"fancy\">Your booking AND caf\u{e9}</p>\r\n";

#[tokio::test]
async fn searches_subject_people_and_body() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["buyer@example.test"], SEARCHABLE).await;
    client.send(&["a@other.test"], HELLO).await;
    let finds = |text: &str| harness.core.search(None, text).unwrap().len();

    let found = [
        "invoice",
        "SHOP",
        "buyer@example.test",
        "buyer@exam",
        "book",
        "cafe",
        "invoice booking",
    ];
    for text in found {
        assert_eq!(finds(text), 1, "{text}");
    }
    for text in ["fancy", "class", "hidden", "ooking", "invoice missing"] {
        assert_eq!(finds(text), 0, "{text}");
    }
    assert_eq!(finds("  "), 2, "blank text finds everything");
}

#[tokio::test]
async fn search_reads_syntax_as_plain_text() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["buyer@example.test"], SEARCHABLE).await;
    let finds = |text: &str| harness.core.search(None, text).unwrap().len();

    assert_eq!(finds("\"final\""), 1);
    assert_eq!(finds("booking AND"), 1);
    assert_eq!(finds("booking OR missing"), 0);
    assert_eq!(finds("subject:invoice"), 0);
    assert_eq!(finds("NOT booking"), 0);
    for text in ["\"", "*", "@", "-", "(", "NEAR(", "^a", "a\0b", "{a}:", "'"] {
        finds(text);
    }
}

#[tokio::test]
async fn search_stays_in_the_mailbox() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "blog", "blog"]).await;
    let blog = harness.mailbox_id("blog");

    let found = harness.core.search(Some(blog), "example").unwrap();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|message| message.mailbox == "blog"));
    assert!(found[0].id > found[1].id, "newest first");
    assert_eq!(harness.core.search(None, "example").unwrap().len(), 3);
}

#[tokio::test]
async fn mail_stored_before_search_existed_is_searchable() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.send(&["buyer@example.test"], SEARCHABLE).await;
    let emptied = harness
        .database()
        .execute("DELETE FROM message_search", [])
        .unwrap();
    assert_eq!(emptied, 1);

    let harness = harness.restart().await;

    for text in ["invoice", "shop", "buyer", "booking"] {
        assert_eq!(harness.core.search(None, text).unwrap().len(), 1, "{text}");
    }
}

#[tokio::test]
async fn deletes_one_message() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "shop", "blog"]).await;
    let messages = harness.core.list_messages(None).unwrap();
    let deleted = messages[1].id;

    harness.core.delete_message(deleted).unwrap();

    assert_eq!(harness.mailboxes(), ["blog", "shop"]);
    assert_eq!(harness.core.search(None, "hello").unwrap().len(), 2);
    assert_eq!(harness.core.open_message(deleted).unwrap(), None);
    assert_eq!(harness.core.raw_source(deleted).unwrap(), None);
    assert_eq!(harness.unread(), [("blog".into(), 1), ("shop".into(), 1)]);
    assert_eq!(harness.changes(), 1);
    harness.core.delete_message(deleted).unwrap();
    assert_eq!(harness.changes(), 1, "it was already gone");
}

#[tokio::test]
async fn clears_a_mailbox_and_keeps_it() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "shop", "blog"]).await;

    let shop = harness.mailbox_id("shop");
    harness.core.clear_mailbox(shop).unwrap();

    assert_eq!(harness.mailboxes(), ["blog"]);
    assert_eq!(harness.unread(), [("blog".into(), 1), ("shop".into(), 0)]);
    assert_eq!(harness.core.search(None, "hello").unwrap().len(), 1);
}

#[tokio::test]
async fn a_deleted_mailbox_returns_with_new_mail() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "shop", "blog"]).await;
    let old = harness.core.list_messages(None).unwrap()[2].id;

    let shop = harness.mailbox_id("shop");
    harness.core.delete_mailbox(shop).unwrap();

    assert_eq!(harness.mailboxes(), ["blog"]);
    assert_eq!(harness.unread(), [("blog".into(), 1)]);
    assert_eq!(harness.core.raw_source(old).unwrap(), None);
    let count = "SELECT COUNT(*) FROM message_search";
    let indexed: u32 = harness
        .database()
        .query_row(count, [], |row| row.get(0))
        .unwrap();
    assert_eq!(indexed, 1, "deleted mail leaves no words behind");

    harness.fill(&["shop"]).await;
    assert_eq!(harness.mailboxes(), ["shop", "blog"]);
}

#[tokio::test]
async fn a_new_mailbox_never_gets_the_id_of_a_deleted_one() {
    let harness = Harness::start().await;
    harness.fill(&["blog", "shop", "shop"]).await;
    // A database from before IDs were kept apart.
    let old_version = "
        PRAGMA foreign_keys = OFF;
        CREATE TABLE old (id INTEGER PRIMARY KEY, name TEXT NOT NULL,
          name_key TEXT NOT NULL UNIQUE, muted INTEGER NOT NULL DEFAULT 0);
        INSERT INTO old SELECT id, name, name_key, 1 FROM mailboxes;
        DROP TABLE mailboxes;
        ALTER TABLE old RENAME TO mailboxes;
        ALTER TABLE messages DROP COLUMN conversation;
        DELETE FROM schema_migrations WHERE version >= 7;";
    harness.database().execute_batch(old_version).unwrap();
    let before = harness.core.list_messages(None).unwrap();

    let harness = harness.restart().await;
    assert_eq!(harness.core.list_messages(None).unwrap(), before);
    assert!(harness
        .core
        .list_mailboxes()
        .unwrap()
        .iter()
        .all(|m| m.muted));

    let shop = harness.mailbox_id("shop");
    harness.core.delete_mailbox(shop).unwrap();
    assert_eq!(harness.mailboxes(), ["blog"], "its messages go with it");
    harness.fill(&["cart"]).await;
    assert_ne!(harness.mailbox_id("cart"), shop);
}

#[tokio::test]
async fn new_mail_removes_the_oldest_in_its_mailbox() {
    let harness = Harness::start().await;
    assert_eq!(harness.core.settings().unwrap().message_limit, 500);
    harness.set_message_limit(2).unwrap();

    harness.fill(&["blog", "shop", "shop"]).await;
    let shop = harness.message_ids("shop");
    assert_eq!(shop.len(), 2, "at the limit nothing is removed");

    let harness = harness.restart().await;
    harness.fill(&["shop"]).await;

    let after = harness.message_ids("shop");
    assert_eq!(after.len(), 2);
    assert_eq!(after[1], shop[0], "the newer of the two stays");
    assert_eq!(harness.message_ids("blog").len(), 1);
}

#[tokio::test]
async fn lowering_the_limit_deletes_the_oldest_mail() {
    let harness = Harness::start().await;
    harness
        .fill(&["shop", "shop", "shop", "blog", "blog"])
        .await;
    let (shop, blog) = (harness.message_ids("shop"), harness.message_ids("blog"));

    assert_eq!(harness.core.count_over_limit(1).unwrap(), 3);
    assert_eq!(harness.core.count_over_limit(2).unwrap(), 1);
    assert_eq!(harness.core.count_over_limit(3).unwrap(), 0);
    assert!(harness.set_message_limit(0).is_err());
    assert_eq!(harness.message_ids("shop"), shop, "nothing changed yet");
    assert_eq!(harness.changes(), 0);

    harness.set_message_limit(1).unwrap();
    assert_eq!(harness.message_ids("shop"), shop[..1]);
    assert_eq!(harness.message_ids("blog"), blog[..1]);
    assert_eq!(harness.changes(), 1);

    harness.set_message_limit(10).unwrap();
    assert_eq!(harness.changes(), 1, "raising the limit deletes nothing");
}

#[tokio::test]
async fn muting_lasts_until_the_mailbox_is_deleted() {
    let harness = Harness::start().await;
    harness.fill(&["shop", "blog"]).await;
    let muted = |harness: &Harness| {
        let mailboxes = harness.core.list_mailboxes().unwrap();
        let names = mailboxes.into_iter().filter(|m| m.muted).map(|m| m.name);
        names.collect::<Vec<_>>()
    };

    let shop = harness.mailbox_id("shop");
    harness.core.set_muted(shop, true).unwrap();
    harness.core.set_muted(shop, true).unwrap();
    assert_eq!(harness.changes(), 1);

    let harness = harness.restart().await;
    assert_eq!(muted(&harness), ["shop"]);

    harness.core.delete_mailbox(shop).unwrap();
    harness.fill(&["shop"]).await;
    assert_eq!(muted(&harness), Vec::<String>::new());
}

#[tokio::test]
async fn finds_what_is_left_of_a_message() {
    let harness = Harness::start().await;
    harness.fill(&["blog", "shop"]).await;
    let message = harness.recorder.messages.lock().unwrap()[1].clone();
    let (message_id, mailbox_id) = (message.id, message.mailbox_id);
    let find = || harness.core.find_place(message_id, mailbox_id).unwrap();

    let place = Place {
        mailbox_id: Some(mailbox_id),
        message_id: Some(message_id),
    };
    assert_eq!(find(), place);

    harness.core.delete_message(message_id).unwrap();
    let place = Place {
        mailbox_id: Some(mailbox_id),
        message_id: None,
    };
    assert_eq!(find(), place);

    harness.core.delete_mailbox(mailbox_id).unwrap();
    assert_eq!(find(), Place::default());
}

#[tokio::test]
async fn the_test_email_arrives_like_any_other() {
    let harness = Harness::start().await;

    harness.core.send_test_email().await.unwrap();

    let message = harness.newest();
    assert_eq!(message.summary.mailbox, "test");
    let subject = message.summary.subject.as_deref();
    assert_eq!(subject, Some("Test email from Mailwerk"));
    let recipients = ["you@example.com", "copy@example.com", "bcc@example.com"];
    assert_eq!(message.summary.recipients, recipients);
    assert_eq!(message.hidden_recipients, ["bcc@example.com"]);
    assert!(message.text.unwrap().contains("is catching your mail"));
    assert!(message.html.unwrap().contains("</html>"));
    let problems = message.checks.problems.iter().map(|problem| problem.title);
    let only_note = ["No List-Unsubscribe header"];
    assert_eq!(problems.collect::<Vec<_>>(), only_note);
    let links: Vec<_> = message.links.iter().map(|link| &link.url).collect();
    let urls = [
        "https://example.com",
        "https://broken.invalid",
        "mailto:hello@example.com",
    ];
    assert_eq!(links, urls);
    let files: Vec<_> = message.attachments.iter().map(|file| &file.name).collect();
    assert_eq!(files, ["test.pdf", "test.csv"]);
    let preview = harness.core.preview_document(message.summary.id).unwrap();
    let preview = String::from_utf8(preview.unwrap().body).unwrap();
    assert!(preview.contains(r#"<img src="part/"#));
    assert_eq!(harness.recorder.messages.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_test_email_needs_a_listening_server() {
    let (_other_app, port) = hold_port();
    let data_dir = tempfile::tempdir().unwrap();
    let recorder = Arc::new(Recorder::default());
    let core = Core::start(data_dir.path(), port, free_port(), recorder)
        .await
        .unwrap();

    let result = core.send_test_email().await;

    assert!(matches!(result, Err(CoreError::NotListening)));
    assert_eq!(core.list_messages(None).unwrap(), []);
}

#[tokio::test]
async fn the_test_email_reports_a_rejection() {
    let harness = Harness::start().await;
    harness.break_storage();

    let error = harness.core.send_test_email().await.unwrap_err();

    assert!(error.to_string().contains("451"), "{error}");
}

fn attachment(headers: &str, body: &str) -> String {
    format!("--b\r\n{headers}\r\n\r\n{body}\r\n")
}

fn mixed(parts: &[String]) -> String {
    let parts = parts.concat();
    format!("Content-Type: multipart/mixed; boundary=b\r\n\r\n{parts}--b--\r\n")
}

#[tokio::test]
async fn attachments_keep_their_exact_bytes() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let bytes: Vec<u8> = (0..=255).cycle().take(5000).collect();
    let encoded = BASE64.encode(&bytes);
    let lines: Vec<_> = encoded.as_bytes().chunks(76).collect();
    let nested = "Subject: Inner\r\n\r\nInner text";
    let sent = mixed(&[
        attachment("Content-Type: text/plain", "Hi"),
        attachment(
            "Content-Type: Application/PDF; name=a.pdf\r\n\
             Content-Disposition: attachment; filename=\"Report 1.pdf\"\r\n\
             Content-Transfer-Encoding: base64",
            &String::from_utf8(lines.join(&b"\r\n"[..])).unwrap(),
        ),
        attachment("Content-Type: message/rfc822", nested),
    ]);
    client.send(&["a@example.test"], &sent).await;

    let message = harness.newest();
    let [report, inner] = &message.attachments[..] else {
        panic!("{:?}", message.attachments);
    };
    let expected = Attachment {
        part: report.part,
        name: "Report 1.pdf".to_owned(),
        content_type: "application/pdf".to_owned(),
        size: bytes.len(),
    };
    assert_eq!(*report, expected);
    let read = |part| harness.core.attachment(message.summary.id, part).unwrap();
    let file = read(report.part).unwrap();
    assert_eq!(file.name, "Report 1.pdf");
    assert!(file.bytes == bytes);
    assert_eq!(inner.name, "attachment.eml");
    assert_eq!(read(inner.part).unwrap().bytes, nested.as_bytes());
    assert_eq!(read(1), None, "the body is not an attachment");
    assert_eq!(read(99), None);
}

#[tokio::test]
async fn images_in_the_html_are_not_attachments() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    client.send(&["a@example.test"], EMBEDDED).await;
    let names = |message: Message| {
        let names = message.attachments.into_iter().map(|a| a.name);
        names.collect::<Vec<_>>()
    };
    assert_eq!(names(harness.newest()), ["a.pdf"]);

    let unused = EMBEDDED
        .replace("cid:logo2@app", "")
        .replace("cid:logo2%40app", "");
    client.send(&["a@example.test"], &unused).await;
    assert_eq!(names(harness.newest()), ["attachment.gif", "a.pdf"]);
}

#[tokio::test]
async fn attachment_names_are_safe_to_save() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let named = |parameter: &str| {
        let headers =
            format!("Content-Type: image/png\r\nContent-Disposition: attachment{parameter}");
        attachment(&headers, "x")
    };
    let sent = mixed(&[
        named("; filename=\"../../etc/passwd\""),
        named("; filename=\"C:\\\\temp\\\\a.txt\""),
        named("; filename=\"..\""),
        named(""),
        named("; filename*=UTF-8''r%C3%A9sum%C3%A9%2Epdf"),
        named("; filename=\"=?UTF-8?B?5L2g5aW9LnR4dA==?=\""),
        named("; filename=\".hidden\""),
        named("; filename=\"PASSWD\""),
    ]);
    client.send(&["a@example.test"], &sent).await;

    let attachments = harness.newest().attachments;
    let names: Vec<_> = attachments.iter().map(|a| a.name.as_str()).collect();
    let expected = [
        "passwd",
        "a.txt",
        "attachment.png",
        "attachment (2).png",
        "résumé.pdf",
        "你好.txt",
        "hidden",
        "PASSWD (2)",
    ];
    assert_eq!(names, expected);
}

#[tokio::test]
async fn a_message_file_is_the_raw_source_named_by_subject() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let long = format!("{}x", "é".repeat(300));
    let cases = [
        ("Order 1/2: done", "Order 1-2- done.eml".to_owned()),
        ("", "message.eml".to_owned()),
        (long.as_str(), format!("{}x.eml", "é".repeat(99))),
    ];

    for (subject, expected) in cases {
        let sent = format!("Subject: {subject}\r\n\r\nHi\r\n");
        client.send(&["a@example.test"], &sent).await;
        let id = harness.newest().summary.id;
        let file = harness.core.message_file(id).unwrap().unwrap();
        assert_eq!(file.name, expected);
        assert_eq!(file.bytes, sent.as_bytes());
    }
    assert_eq!(harness.core.message_file(99).unwrap(), None);
}

/// A web server that records requests as "METHOD /path".
struct Site {
    port: u16,
    requests: Arc<Mutex<Vec<String>>>,
}

impl Site {
    async fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let recorded = requests.clone();
        tokio::spawn(async move {
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                tokio::spawn(answer(BufReader::new(stream), recorded.clone()));
            }
        });
        Self { port, requests }
    }

    fn requests(&self) -> Vec<String> {
        let mut requests = self.requests.lock().unwrap().clone();
        requests.sort();
        requests
    }
}

async fn answer(mut stream: BufReader<TcpStream>, recorded: Arc<Mutex<Vec<String>>>) {
    let mut first_line = String::new();
    stream.read_line(&mut first_line).await.unwrap();
    let request = first_line.trim_end_matches(" HTTP/1.1\r\n").to_owned();
    recorded.lock().unwrap().push(request.clone());
    let mut line = String::new();
    while stream.read_line(&mut line).await.unwrap() > 2 {
        line.clear();
    }
    let (method, path) = request.split_once(' ').unwrap();
    let status = match (method, path) {
        (_, "/ok") | ("GET", "/no-head") => "200 OK",
        ("HEAD", "/no-head") => "405 Method Not Allowed",
        (_, "/moved") => "302 Found\r\nLocation: /ok",
        (_, "/loop") => "302 Found\r\nLocation: /loop",
        (_, "/silent") => std::future::pending().await,
        _ => "404 Not Found",
    };
    let reply = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    stream.write_all(reply.as_bytes()).await.unwrap();
}

async fn receive_html(harness: &Harness, html: &str) -> Message {
    let mut client = Client::connect(harness.port).await;
    let sent = format!("Content-Type: text/html\r\n\r\n{html}\r\n");
    client.send(&["a@example.test"], &sent).await;
    harness.newest()
}

fn links(message: &Message) -> Vec<(&str, &str)> {
    let links = message.links.iter();
    links.map(|l| (l.text.as_str(), l.url.as_str())).collect()
}

#[tokio::test]
async fn lists_the_links_of_the_html() {
    let harness = Harness::start().await;
    let html = "<style>a{content:\"<a href='http://no.test'>\"}</style><!-- <a href=http://no.test> -->\
        <a href='http://a.test/?x=1&amp;y=2'>Reset <b>your</b><br>password</a> after\
        <A HREF=\"mailto:me@a.test\">Mail</A><a href='#top'>Top</a><a name=x>Anchor</a>\
        <a href='http://a.test/logo'><img src=x alt='Our logo'></a><a href='http://a.test/logo'></a>";

    let message = receive_html(&harness, html).await;

    let expected = [
        ("Reset your password", "http://a.test/?x=1&y=2"),
        ("Mail", "mailto:me@a.test"),
        ("Our logo", "http://a.test/logo"),
        ("", "http://a.test/logo"),
    ];
    assert_eq!(links(&message), expected);
}

#[tokio::test]
async fn lists_the_links_of_a_message_without_html() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let sent =
        "Subject: Hi\r\n\r\nSee https://a.test/x. (Or <http://b.test/y_(z)>, https://c.test/!)\r\n";

    client.send(&["a@example.test"], sent).await;

    let expected = [
        ("", "https://a.test/x"),
        ("", "http://b.test/y_(z)"),
        ("", "https://c.test/"),
    ];
    assert_eq!(links(&harness.newest()), expected);
}

fn problems(message: &Message) -> Vec<&str> {
    let problems = message.checks.problems.iter();
    problems.map(|problem| problem.title).collect()
}

#[tokio::test]
async fn finds_no_problem_in_a_complete_email() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    let html = "<img src='https://shop.com/logo.png'><p>Hi Ann, your order has shipped today.</p>\
        <a href='https://shop.com/order'>Track it</a> <a href='https://www.shop.com/a'>shop.com</a>\
        <a href='https://shop.com/b'>https://help.shop.com/b</a>\
        <a href='https://click.shop.co.uk/c'>Open app.shop.co.uk.</a>\
        <a href='https://docs.example.com/'>notes.md</a> <a href='mailto:a@shop.com'>a@shop.com</a>";
    let sent = format!(
        "Date: Tue, 01 Dec 2026 10:00:00 +0000\r\nMessage-ID: <1@shop.com>\r\n\
         List-Unsubscribe: <https://shop.com/out>\r\n\
         Content-Type: multipart/alternative; boundary=b\r\n\r\n\
         --b\r\nContent-Type: text/plain\r\n\r\nHi\r\n\
         --b\r\nContent-Type: text/html\r\n\r\n{html}\r\n--b--\r\n"
    );

    client.send(&["a@example.test"], &sent).await;

    let checks = harness.newest().checks;
    assert_eq!(checks.problems, []);
    assert_eq!(checks.unsupported_features, Vec::<&Feature>::new());
}

#[tokio::test]
async fn finds_problems_in_the_headers_and_the_html() {
    let harness = Harness::start().await;
    let html = "<img src='http://localhost:8000/logo.png'>\
        <a href='https://evil.com/login'>https://bank.com</a>\
        <a href='https://notshop.com/'>shop.com</a>\
        <a href='https://evil.com/'>Log in to paypal.com</a>\
        <a href='https://evil.co.uk/'>hsbc.co.uk</a><a href='http://app.test/reset'>Reset</a>\
        <a href='http://app.test/reset'></a><a href='http://192.168.1.5/'>shop.com</a>";

    let message = receive_html(&harness, html).await;

    let expected = [
        "No plain text version",
        "No Date header",
        "No Message-ID header",
        "A link shows one site and opens another",
        "Almost no text beside the images",
        "Addresses that work only on this computer or network",
        "No List-Unsubscribe header",
    ];
    assert_eq!(problems(&message), expected);
    let examples = |title: &str| {
        let mut problems = message.checks.problems.iter();
        let problem = problems.find(|problem| problem.title == title);
        problem.unwrap().examples.clone()
    };
    let misleading = [
        "\"https://bank.com\" opens https://evil.com/login",
        "\"shop.com\" opens https://notshop.com/",
        "\"Log in to paypal.com\" opens https://evil.com/",
        "\"hsbc.co.uk\" opens https://evil.co.uk/",
    ];
    assert_eq!(examples(expected[3]), misleading);
    let local = [
        "http://app.test/reset",
        "http://192.168.1.5/",
        "http://localhost:8000/logo.png",
    ];
    assert_eq!(examples(expected[5]), local);
}

#[tokio::test]
async fn tells_an_image_only_email_from_a_short_one() {
    let harness = Harness::start().await;
    let hero = "<title>Our biggest sale of the whole year starts today, so do not miss it</title>\
        <a href='https://shop.com/view'>View in browser, or read this very long link text that \
        describes the entire sale from beginning to end</a><img src=a.png width=600>\
        <p><a href='https://shop.com/out'>Unsubscribe</a> Shop Inc, 1 Main Street, Springfield</p>";
    let japanese =
        "ご注文ありがとうございます。商品は本日発送いたしました。到着まで三日ほどお待ちください。";
    let cases = [
        (hero.to_owned(), true),
        ("<img src=a.png style='width: 100%'>".to_owned(), true),
        ("<img src=a.png>".to_owned(), true),
        ("<img src=logo.png>Your code: 123456".to_owned(), false),
        (
            format!("<img src=hero.png width=600><p>{japanese}</p>"),
            false,
        ),
        (
            "<img src=t.gif width=1><a href='https://shop.com/r'>Reset</a>".to_owned(),
            false,
        ),
    ];

    for (html, expected) in cases {
        let message = receive_html(&harness, &html).await;
        let found = problems(&message).contains(&"Almost no text beside the images");
        assert_eq!(found, expected, "{html}");
    }
}

/// A key for each word once held a copy of the property name.
#[tokio::test]
async fn a_very_long_property_name_does_not_fill_the_memory() {
    let words: Vec<_> = (0..20_000).map(|n| format!("w{n}")).collect();
    let css = format!("{}:{}", "p".repeat(200_000), words.join(" "));

    let features = html_features::find(&format!("<p style='{css}'>"), &checks::KNOWN_KEYS);

    assert_eq!(features.keys.len(), 0);
}

#[tokio::test]
async fn finds_html_and_css_that_clients_do_not_support() {
    let harness = Harness::start().await;
    let cases: [(&str, &[&str]); 9] = [
        ("<p style='color: red; margin: 0 auto'>Hi</p>", &[]),
        (
            "<div style='DISPLAY: Flex; gap:8px'>",
            &["display:flex", "gap, column-gap, row-gap"],
        ),
        ("<div style='display:block'>flex gap calc()</div>", &[]),
        (
            "<style>a{width:calc(100% - 2rem)}</style>",
            &["CSS calc() function", "rem unit"],
        ),
        (
            "<style>@media (prefers-color-scheme:dark){a:hover>b{color:red}}</style>",
            &[
                "@media (prefers-color-scheme)",
                ":hover",
                "@media",
                "Child combinator",
            ],
        ),
        // Neither the comment, the string, nor the address holds declarations.
        (
            "<style>/* a{gap:1px} */ a{content:\"; gap:1px\"; color:red}</style>\
             <p style='background:url(data:image/png;gap:1px)'>",
            &[],
        ),
        ("<!-- <video></video> --><p>&lt;video&gt;</p>", &[]),
        (
            "<video></video><img srcset='a 2x' src='a.webp?x=1'>",
            &[
                "srcset and sizes attributes",
                "<video> element",
                "webP image format",
            ],
        ),
        (
            "<button>Go</button><link rel=stylesheet href=x>",
            &["<link> element", "<button type=\"submit\"> element"],
        ),
    ];

    for (html, expected) in cases {
        let checks = receive_html(&harness, html).await.checks;
        let features = checks.unsupported_features.iter();
        let mut titles: Vec<_> = features.map(|feature| feature.title.as_str()).collect();
        titles.sort();
        let mut expected = expected.to_vec();
        expected.sort();
        assert_eq!(titles, expected, "{html}");
    }

    let checks = receive_html(&harness, "<p style='display:flex'>")
        .await
        .checks;
    let flex = checks.unsupported_features[0];
    assert_eq!(flex.unsupported, ["Outlook (classic Windows)"]);
    assert!(flex.advice.contains("tables"));
}

#[tokio::test]
async fn requests_links_only_when_asked() {
    let harness = Harness::start().await;
    let site = Site::start().await;
    let address = format!("http://127.0.0.1:{}", site.port);
    let sent = format!(
        "List-Unsubscribe: <{address}/out>\r\nContent-Type: text/html\r\n\r\n\
         <a href='{address}/ok'>One</a>\r\n"
    );

    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], &sent).await;
    let message = harness.newest();
    assert_eq!(message.unsubscribe_links, [format!("{address}/out")]);
    let id = message.summary.id;
    harness.core.search(None, "one").unwrap();
    harness.preview();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(site.requests(), Vec::<String>::new());

    harness.core.check_links(id).await.unwrap();
    assert_eq!(site.requests(), ["HEAD /ok"]);
}

#[tokio::test]
async fn reports_what_each_link_answers() {
    let harness = Harness::start().await;
    let site = Site::start().await;
    let closed = free_port();
    let at = |path: &str| format!("http://127.0.0.1:{}{path}", site.port);
    let urls = [
        at("/ok"),
        at("/ok"),
        at("/ok#part"),
        at("/missing"),
        at("/no-head"),
        at("/loop"),
        format!("http://127.0.0.1:{closed}/"),
        "mailto:a@example.test".to_owned(),
        "/relative".to_owned(),
    ];
    let html: String = urls
        .iter()
        .map(|u| format!("<a href='{u}'>x</a>"))
        .collect();
    let id = receive_html(&harness, &html).await.summary.id;

    let checked = harness.core.check_links(id).await.unwrap();

    let result = |url: &str| {
        let mut found = checked.iter().filter(|checked| checked.url == url);
        let first: Option<&CheckedLink> = found.next();
        assert!(found.next().is_none(), "{url} has one result");
        first.map(|checked| checked.result.clone())
    };
    assert_eq!(result(&at("/ok")), Some(LinkResult::Working { code: 200 }));
    assert_eq!(result(&at("/ok#part")), result(&at("/ok")));
    assert_eq!(
        result(&at("/missing")),
        Some(LinkResult::Broken { code: 404 })
    );
    assert_eq!(
        result(&at("/no-head")),
        Some(LinkResult::Working { code: 200 })
    );
    let reason = "more than 5 redirects".to_owned();
    assert_eq!(
        result(&at("/loop")),
        Some(LinkResult::Unreachable { reason })
    );
    let Some(LinkResult::Unreachable { reason }) = result(&urls[6]) else {
        panic!("{checked:?}");
    };
    assert!(reason.contains("refused"), "{reason}");
    assert_eq!(result(&urls[7]), None);
    assert_eq!(result(&urls[8]), None);

    let mut requests = vec!["GET /no-head", "HEAD /missing", "HEAD /no-head", "HEAD /ok"];
    requests.extend(["HEAD /loop"; 6]);
    requests.sort();
    assert_eq!(site.requests(), requests);
}

#[tokio::test]
async fn follows_a_redirect_to_the_page() {
    let harness = Harness::start().await;
    let site = Site::start().await;
    let html = format!("<a href='http://127.0.0.1:{}/moved'>x</a>", site.port);
    let id = receive_html(&harness, &html).await.summary.id;

    let checked = harness.core.check_links(id).await.unwrap();

    assert_eq!(checked[0].result, LinkResult::Working { code: 200 });
    assert_eq!(site.requests(), ["HEAD /moved", "HEAD /ok"]);
}

#[tokio::test]
async fn gives_up_on_a_silent_link() {
    let harness = Harness::start().await;
    let site = Site::start().await;
    let html = format!("<a href='http://127.0.0.1:{}/silent'>x</a>", site.port);
    let id = receive_html(&harness, &html).await.summary.id;

    // The clock jumps ahead whenever every task waits.
    tokio::time::pause();
    let start = Instant::now();
    let checked = harness.core.check_links(id).await.unwrap();

    assert_eq!(start.elapsed().as_secs_f64().round(), 10.0);
    let reason = "no reply within 10 seconds".to_owned();
    assert_eq!(checked[0].result, LinkResult::Unreachable { reason });
}

/// Talks to the MCP endpoint over plain HTTP, as an agent would.
struct Agent {
    http: reqwest::Client,
    url: String,
    token: String,
}

impl Agent {
    /// Turns agent access on.
    async fn connect(harness: &Harness) -> Self {
        let access = harness.core.set_agent_access(true).await.unwrap().unwrap();
        Self::new(&access)
    }

    fn new(access: &AgentAccess) -> Self {
        let ServerState::Listening { port } = access.server else {
            panic!("the endpoint is not listening: {:?}", access.server);
        };
        Self {
            http: reqwest::Client::new(),
            url: format!("http://127.0.0.1:{port}/mcp"),
            token: access.token.clone(),
        }
    }

    fn request(&self, tool: &str, arguments: Value) -> reqwest::RequestBuilder {
        let call = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": tool, "arguments": arguments },
        });
        self.http
            .post(&self.url)
            .timeout(REPLY_TIMEOUT)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json")
            .body(call.to_string())
    }

    async fn send(&self, tool: &str, arguments: Value) -> reqwest::Result<reqwest::Response> {
        let request = self.request(tool, arguments);
        request.bearer_auth(&self.token).send().await
    }

    async fn result(&self, tool: &str, arguments: Value) -> Value {
        let response = self.send(tool, arguments).await.unwrap();
        assert_eq!(response.status(), 200);
        let reply: Value = serde_json::from_str(&response.text().await.unwrap()).unwrap();
        reply["result"].clone()
    }

    async fn call(&self, tool: &str, arguments: Value) -> Value {
        let result = self.result(tool, arguments).await;
        assert_ne!(result["isError"], true, "{result}");
        result["structuredContent"].clone()
    }

    async fn error(&self, tool: &str, arguments: Value) -> String {
        let result = self.result(tool, arguments).await;
        assert_eq!(result["isError"], true, "{result}");
        result["content"][0]["text"].as_str().unwrap().to_owned()
    }
}

#[tokio::test]
async fn agents_are_kept_out_until_access_is_on() {
    let harness = Harness::start().await;
    assert_eq!(harness.core.agent_access(), None);
    assert_eq!(harness.core.move_agent_port().await.unwrap(), None);
    assert!(TcpStream::connect(("127.0.0.1", harness.agent_port))
        .await
        .is_err());

    harness.fill(&["Shop", "Blog", "Shop"]).await;
    let agent = Agent::connect(&harness).await;

    let expected = json!({ "mailboxes": [
        { "name": "Blog", "unread": 1 },
        { "name": "Shop", "unread": 2 },
    ]});
    assert_eq!(agent.call("list_mailboxes", json!({})).await, expected);
}

#[tokio::test]
async fn refuses_requests_that_an_agent_would_not_send() {
    let harness = Harness::start().await;
    harness.fill(&["Shop"]).await;
    let agent = Agent::connect(&harness).await;
    let request = || agent.request("list_mailboxes", json!({}));
    let with_token = || request().bearer_auth(&agent.token);

    let refused = [
        ("no token", request(), 401),
        ("wrong token", request().bearer_auth("wrong"), 401),
        (
            "a web page",
            with_token().header("Origin", "https://evil.test"),
            403,
        ),
        (
            "a page served from this computer",
            with_token().header("Origin", "http://localhost:3000"),
            403,
        ),
        (
            "another host",
            with_token().header("Host", "evil.test"),
            403,
        ),
    ];

    for (sender, request, status) in refused {
        let response = request.send().await.unwrap();
        assert_eq!(response.status(), status, "{sender}");
        let body = response.text().await.unwrap();
        assert!(!body.contains("Shop"), "{sender} got {body}");
    }
}

#[tokio::test]
async fn turning_access_off_closes_open_connections() {
    let harness = Harness::start().await;
    let access = harness.core.set_agent_access(true).await.unwrap().unwrap();
    let port = access.server.port();
    let mut open = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let request = b"GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n";
    open.write_all(request).await.unwrap();
    let mut reply = [0; 12];
    open.read_exact(&mut reply).await.unwrap();
    assert_eq!(&reply, b"HTTP/1.1 401");

    assert_eq!(harness.core.set_agent_access(false).await.unwrap(), None);

    let mut rest = Vec::new();
    let closed = timeout(REPLY_TIMEOUT, open.read_to_end(&mut rest)).await;
    assert!(closed.is_ok(), "the connection is still open");
    wait_until_closed(port).await;
    let harness = harness.restart().await;
    assert_eq!(harness.core.agent_access(), None);
}

#[tokio::test]
async fn agent_access_survives_a_restart_and_a_pause() {
    let harness = Harness::start().await;
    let access = harness.core.set_agent_access(true).await.unwrap();
    let port = access.as_ref().unwrap().server.port();
    assert_eq!(port, harness.agent_port);

    harness.core.set_agent_access(false).await.unwrap();
    wait_until_closed(port).await;
    assert_eq!(harness.core.set_agent_access(true).await.unwrap(), access);

    let Harness { core, data_dir, .. } = harness;
    drop(core);
    wait_until_closed(port).await;
    let harness = Harness::start_in(data_dir).await;
    assert_eq!(harness.core.agent_access(), access);
    let agent = Agent::new(&access.unwrap());
    agent.call("list_mailboxes", json!({})).await;
}

#[tokio::test]
async fn a_taken_agent_port_is_reported_until_the_user_moves_it() {
    let harness = Harness::start().await;
    let (other_app, taken) = hold_port();
    let Harness { core, data_dir, .. } = harness;
    drop(core);
    let recorder = Arc::new(Recorder::default());
    let smtp_port = free_port();
    let core = Core::start(data_dir.path(), smtp_port, taken, recorder)
        .await
        .unwrap();

    // The first time, no agent knows the port yet, so another one will do.
    let first = core.set_agent_access(true).await.unwrap().unwrap();
    let port = first.server.port();
    assert!(port > taken);
    Agent::new(&first).call("list_mailboxes", json!({})).await;
    drop(other_app);

    // From then on, agents hold the address, so the endpoint stays there.
    core.set_agent_access(false).await.unwrap();
    wait_until_closed(port).await;
    let other_app = std::net::TcpListener::bind(("::", port)).unwrap();
    for _ in 0..2 {
        let access = core.set_agent_access(true).await.unwrap().unwrap();
        assert_taken(&access.server, port);
    }
    Client::connect(smtp_port).await;

    let moved = core.move_agent_port().await.unwrap().unwrap();
    assert!(moved.server.port() > port);
    assert_eq!(moved.token, first.token);
    Agent::new(&moved).call("list_mailboxes", json!({})).await;
    drop(other_app);
}

#[tokio::test]
async fn retries_a_taken_agent_port() {
    let harness = Harness::start().await;
    let access = harness.core.set_agent_access(true).await.unwrap().unwrap();
    harness.core.set_agent_access(false).await.unwrap();
    let port = access.server.port();
    wait_until_closed(port).await;
    let other_app = std::net::TcpListener::bind(("::", port)).unwrap();
    let taken = harness.core.set_agent_access(true).await.unwrap().unwrap();
    assert_taken(&taken.server, port);

    drop(other_app);
    wait_until_closed(port).await;

    let retried = harness.core.set_agent_access(true).await.unwrap();
    assert_eq!(retried, Some(access));
}

fn subjects(found: &Value) -> Vec<&str> {
    let messages = found["messages"].as_array().unwrap().iter();
    messages.map(|m| m["subject"].as_str().unwrap()).collect()
}

#[tokio::test]
async fn agents_search_by_project_and_text() {
    let harness = Harness::start().await;
    for (project, subject) in [("Shop", "One"), ("Shop", "Two"), ("Blog", "Three")] {
        let mut client = Client::connect(harness.port).await;
        client.login(project, "").await;
        let sent = format!("From: app@example.test\r\nSubject: {subject}\r\n\r\nHello\r\n");
        client.send(&["a@example.test"], &sent).await;
    }
    let agent = Agent::connect(&harness).await;

    let all = agent.call("search_messages", json!({})).await;
    assert_eq!(subjects(&all), ["Three", "Two", "One"]);

    let shop = json!({ "mailbox": " SHOP ", "limit": 1 });
    let newest = agent.call("search_messages", shop).await;
    let summary = harness.core.search(None, "two").unwrap().remove(0);
    let expected = json!({ "total": 2, "messages": [{
        "id": summary.id,
        "mailbox": "Shop",
        "sender": summary.sender,
        "recipients": { "total": 1, "items": ["a@example.test"] },
        "subject": "Two",
        "received_at": summary.received_at,
    }]});
    assert_eq!(newest, expected);

    let text = json!({ "mailbox": "shop", "text": "hello one" });
    let found = agent.call("search_messages", text).await;
    assert_eq!(subjects(&found), ["One"]);

    let unknown = json!({ "mailbox": "shpo" });
    let error = agent.error("search_messages", unknown).await;
    assert!(error.contains("\"shpo\"") && error.contains("MAIL_USERNAME"));
}

#[tokio::test]
async fn a_search_returns_a_limited_number_of_messages() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    for _ in 0..101 {
        client.send(&["a@example.test"], HELLO).await;
    }
    let agent = Agent::connect(&harness).await;

    for (arguments, returned) in [(json!({}), 20), (json!({ "limit": 5000 }), 100)] {
        let found = agent.call("search_messages", arguments).await;
        assert_eq!(found["total"], 101);
        assert_eq!(subjects(&found).len(), returned);
    }
}

#[tokio::test]
async fn agents_read_a_message_and_leave_it_unread() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.login("Shop", "").await;
    let html = "<a href='https://shop.test/reset'>Reset</a>";
    let sent = format!(
        "To: ann@example.test\r\nX-Order: 7\r\n{}",
        mixed(&[
            attachment("Content-Type: text/plain", "Reset it here"),
            attachment("Content-Type: text/html", html),
            attachment(
                "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename=a.pdf",
                "PDF",
            ),
        ])
    );
    client
        .send(&["ann@example.test", "bcc@example.test"], &sent)
        .await;
    let agent = Agent::connect(&harness).await;
    let id = harness.newest().summary.id;

    let message = agent.call("read_message", json!({ "id": id })).await;

    assert_eq!(message["id"], id);
    assert_eq!(message["mailbox"], "Shop");
    assert_eq!(message["envelope_from"], "app@example.test");
    let hidden = json!({ "total": 1, "items": ["bcc@example.test"] });
    assert_eq!(message["hidden_recipients"], hidden);
    let order = json!({ "name": "X-Order", "value": "7" });
    assert!(message["headers"]["items"]
        .as_array()
        .unwrap()
        .contains(&order));
    let text = message["text"]["content"].as_str().unwrap();
    assert_eq!(text.trim(), "Reset it here");
    let link = json!([{ "text": "Reset", "url": "https://shop.test/reset" }]);
    assert_eq!(message["links"]["items"], link);
    let file = json!([{ "name": "a.pdf", "content_type": "application/pdf", "size": 3 }]);
    assert_eq!(message["attachments"]["items"], file);
    assert_eq!(message["html"], Value::Null);
    assert_eq!(message["has_html"], true);

    let with_html = json!({ "id": id, "include_html": true });
    let message = agent.call("read_message", with_html).await;
    assert_eq!(
        message["html"]["content"].as_str().unwrap().trim_end(),
        html
    );

    assert_eq!(harness.unread(), [("Shop".to_owned(), 1)]);
    harness.core.delete_message(id).unwrap();
    let error = agent.error("read_message", json!({ "id": id })).await;
    assert!(error.contains("deleted"), "{error}");
}

#[tokio::test]
async fn a_long_body_is_cut_and_says_so() {
    let harness = Harness::start().await;
    let line = format!("{}\r\n", "é".repeat(100));
    let body = line.repeat(500);
    let sent = format!("Content-Type: text/html; charset=utf-8\r\n\r\n{body}");
    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], &sent).await;
    let agent = Agent::connect(&harness).await;
    let id = harness.newest().summary.id;

    let message = agent.call("read_message", json!({ "id": id })).await;

    let full_length = harness.newest().html.unwrap().chars().count();
    assert!(full_length > 40_000);
    let html = &message["html"];
    assert_eq!(html["content"].as_str().unwrap().chars().count(), 40_000);
    assert_eq!(html["is_cut"], true);
    assert_eq!(html["full_length"], full_length);
}

/// Makes every read of the database wait until this is dropped, for up to the
/// 5 seconds that SQLite retries.
fn hold_database(harness: &Harness) -> rusqlite::Connection {
    let database = harness.database();
    database.execute_batch("BEGIN EXCLUSIVE").unwrap();
    database
}

/// Enough for a request to reach its tool.
const TOOL_START: Duration = Duration::from_millis(200);

#[tokio::test]
async fn agents_stay_out_even_if_turning_access_off_is_not_saved() {
    let harness = Harness::start().await;
    let agent = Agent::connect(&harness).await;
    let database = harness.database();
    database.execute_batch("DROP TABLE settings").unwrap();

    let result = harness.core.set_agent_access(false).await;

    assert!(matches!(result, Err(CoreError::AgentsOffNotSaved(_))));
    assert_eq!(harness.core.agent_access(), None);
    assert!(agent.send("list_mailboxes", json!({})).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_access_off_ends_a_running_read() {
    let harness = Harness::start().await;
    let agent = Agent::connect(&harness).await;
    let database = hold_database(&harness);
    let reading = tokio::spawn(async move { agent.send("list_mailboxes", json!({})).await });
    tokio::time::sleep(TOOL_START).await;
    assert!(!reading.is_finished());

    let core = Arc::new(harness.core);
    let turning_off = tokio::spawn({
        let core = core.clone();
        async move { core.set_agent_access(false).await }
    });

    // The database is still held, so the read has not ended by itself.
    let ended = timeout(Duration::from_secs(1), reading).await;
    assert!(ended.expect("the agent still waits").unwrap().is_err());
    drop(database);
    assert_eq!(turning_off.await.unwrap().unwrap(), None);
}

#[tokio::test]
async fn a_slow_read_does_not_hold_up_smtp() {
    let harness = Harness::start().await;
    let agent = Agent::connect(&harness).await;
    let database = hold_database(&harness);
    let reading = tokio::spawn(async move { agent.send("list_mailboxes", json!({})).await });
    tokio::time::sleep(TOOL_START).await;

    let greeted = timeout(Duration::from_secs(1), Client::connect(harness.port)).await;

    assert!(greeted.is_ok() && !reading.is_finished());
    drop(database);
    assert_eq!(reading.await.unwrap().unwrap().status(), 200);
}

#[tokio::test]
async fn idle_agent_connections_close_and_free_their_place() {
    let harness = Harness::start().await;
    let agent = Agent::connect(&harness).await;
    let mut idle = Vec::new();
    for _ in 0..mcp::MAX_CONNECTIONS {
        let address = ("127.0.0.1", harness.agent_port);
        idle.push(TcpStream::connect(address).await.unwrap());
    }
    let mut waiting = Box::pin(agent.send("list_mailboxes", json!({})));
    let early = timeout(Duration::from_millis(300), &mut waiting).await;
    assert!(early.is_err(), "the limit let another connection in");
    Client::connect(harness.port).await;

    drop(idle.pop());
    assert_eq!(waiting.await.unwrap().status(), 200);

    tokio::time::pause();
    tokio::time::advance(mcp::IDLE_TIMEOUT).await;
    tokio::time::resume();
    let mut rest = Vec::new();
    for connection in &mut idle {
        let closed = timeout(REPLY_TIMEOUT, connection.read_to_end(&mut rest)).await;
        closed.expect("an idle connection is still open").unwrap();
    }
}

#[tokio::test]
async fn explains_the_tray_icon_only_once() {
    let harness = Harness::start().await;
    assert!(harness.core.take_tray_hint().unwrap());
    assert!(!harness.core.take_tray_hint().unwrap());
}

#[tokio::test]
async fn only_this_computer_can_connect() {
    let harness = Harness::start().await;
    harness.core.set_agent_access(true).await.unwrap();

    for port in [harness.port, harness.agent_port] {
        // macOS allows this beside a loopback listener, and refuses it beside
        // one that listens on every interface.
        let everywhere = std::net::TcpListener::bind(("0.0.0.0", port));
        assert!(everywhere.is_ok(), "port {port} is open to the network");
    }
}

#[tokio::test]
async fn a_replaced_token_stops_working() {
    let harness = Harness::start().await;
    assert_eq!(harness.core.replace_agent_token().await.unwrap(), None);
    let old = Agent::connect(&harness).await;
    old.call("list_mailboxes", json!({})).await;

    let access = harness.core.replace_agent_token().await.unwrap().unwrap();

    let refused = old.send("list_mailboxes", json!({})).await.unwrap();
    assert_eq!(refused.status(), 401);
    let new = Agent::new(&access);
    assert_eq!(new.url, old.url);
    new.call("list_mailboxes", json!({})).await;

    harness.core.set_agent_access(false).await.unwrap();
    wait_until_closed(harness.agent_port).await;
    let saved = harness.core.set_agent_access(true).await.unwrap();
    assert_eq!(saved, Some(access));
}

#[tokio::test]
async fn long_lists_and_values_are_cut() {
    let harness = Harness::start().await;
    let recipients: Vec<_> = (0..30).map(|n| format!("{n}@example.test")).collect();
    let recipients: Vec<_> = recipients.iter().map(String::as_str).collect();
    let long = "x".repeat(5_000);
    let links = "<a href='http://a.test/'>Go</a>".repeat(150);
    let sent = format!(
        "Content-Type: text/html\r\nX-Long: {long}\r\n\r\n\
         <a href='http://a.test/{long}'>{long}</a>\r\n{links}\r\n"
    );
    let mut client = Client::connect(harness.port).await;
    client.send(&recipients, &sent).await;
    let agent = Agent::connect(&harness).await;
    let id = harness.newest().summary.id;

    let message = agent.call("read_message", json!({ "id": id })).await;

    let returned = |name: &str| {
        let items = message[name]["items"].as_array().unwrap().len();
        (message[name]["total"].as_i64().unwrap(), items)
    };
    assert_eq!(returned("recipients"), (30, 20));
    assert_eq!(returned("links"), (151, 100));
    let headers = message["headers"]["items"].as_array().unwrap();
    let header = headers.iter().find(|h| h["name"] == "X-Long").unwrap();
    let link = &message["links"]["items"][0];
    for value in [&header["value"], &link["text"], &link["url"]] {
        let value = value.as_str().unwrap();
        assert_eq!(value.chars().count(), 2_001);
        assert!(value.ends_with('…'));
    }
}

#[tokio::test]
async fn refuses_a_search_with_too_many_words() {
    let harness = Harness::start().await;
    let agent = Agent::connect(&harness).await;

    let most = json!({ "text": "a ".repeat(20) });
    agent.call("search_messages", most).await;

    let too_many = json!({ "text": "a ".repeat(21) });
    let error = agent.error("search_messages", too_many).await;
    assert!(error.contains("20 words"), "{error}");
}

#[tokio::test]
async fn a_link_with_many_brackets_is_read_quickly() {
    let harness = Harness::start().await;
    let brackets = format!("{}\r\n", ")".repeat(40_000));
    let mut client = Client::connect(harness.port).await;
    let sent = format!("Subject: Hi\r\n\r\nhttp://a.test/(b){brackets}");
    client.send(&["a@example.test"], &sent).await;

    let start = Instant::now();
    let message = harness.newest();

    assert_eq!(links(&message), [("", "http://a.test/(b)")]);
    assert!(start.elapsed() < Duration::from_secs(2));
}
