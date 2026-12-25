//! Every test sends real SMTP over TCP and reads the result through [`Core`].

use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::{timeout, Instant},
};

use super::{
    smtp::MAX_MESSAGE_SIZE, Core, CoreError, EventSink, Message, MessageSummary, Place, Resource,
    ServerState, Settings,
};

const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Recorder {
    messages: Mutex<Vec<MessageSummary>>,
    changes: AtomicUsize,
    server_states: Mutex<Vec<ServerState>>,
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

    fn settings_changed(&self, settings: &Settings) {
        self.settings.lock().unwrap().push(settings.clone());
    }
}

struct Harness {
    core: Core,
    port: u16,
    recorder: Arc<Recorder>,
    data_dir: TempDir,
}

impl Harness {
    async fn start() -> Self {
        Self::start_in(tempfile::tempdir().unwrap()).await
    }

    async fn start_in(data_dir: TempDir) -> Self {
        let port = free_port();
        let recorder = Arc::new(Recorder::default());
        let core = Core::start(data_dir.path(), port, recorder.clone())
            .await
            .unwrap();
        assert_eq!(core.server_state(), ServerState::Listening { port });
        Self {
            core,
            port,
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
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            return port;
        }
    }
}

/// Holds a port on all interfaces, not only on loopback.
fn hold_port() -> (std::net::TcpListener, u16) {
    let listener = std::net::TcpListener::bind("[::]:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

/// A dropped core closes its port on the runtime's next turn.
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
    let plain = |password: &str| BASE64.encode(format!("PROCURA\0PROCURA\0{password}"));

    for password in ["secret", ""] {
        let mut client = Client::connect(harness.port).await;
        client.login("CLOVERLY", password).await;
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

    let one_round = ["PROCURA", "PROCURA", "CLOVERLY"];
    assert_eq!(harness.mailboxes(), [one_round, one_round].concat());
}

#[tokio::test]
async fn mailbox_names_ignore_case_and_outer_spaces() {
    let harness = Harness::start().await;

    for username in ["Cloverly", "CLOVERLY", " cloverly "] {
        let mut client = Client::connect(harness.port).await;
        client.login(username, "").await;
        client.send(&["a@example.test"], HELLO).await;
    }

    assert_eq!(harness.mailboxes(), ["Cloverly"; 3]);
}

#[tokio::test]
async fn mail_without_a_username_goes_to_unsorted() {
    let harness = Harness::start().await;

    let mut client = Client::connect(harness.port).await;
    client.send(&["a@example.test"], HELLO).await;

    let mut client = Client::connect(harness.port).await;
    client.login("  ", "secret").await;
    client.send(&["a@example.test"], HELLO).await;

    assert_eq!(harness.mailboxes(), ["Unsorted"; 2]);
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
    client.login("CLOVERLY", "").await;
    client.send(&["a@example.test"], HELLO).await;
    let before = harness.newest();

    let harness = harness.restart().await;

    assert_eq!(harness.newest(), before);
}

#[tokio::test]
async fn refuses_a_port_held_on_all_interfaces() {
    let (_other_app, port) = hold_port();
    let data_dir = tempfile::tempdir().unwrap();

    let core = Core::start(data_dir.path(), port, Arc::new(Recorder::default()))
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
    let database = rusqlite::Connection::open(harness.data_dir.path().join("mail.db")).unwrap();
    database
        .execute_batch("DROP TABLE message_sources")
        .unwrap();

    client.start_data(&["a@example.test"]).await;
    client.expect(&format!("{HELLO}."), "451").await;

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
async fn reset_clears_the_current_message_and_keeps_the_login() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;
    client.login("CLOVERLY", "").await;
    client.expect("MAIL FROM:<old@example.test>", "250").await;
    client.expect("RCPT TO:<old@example.test>", "250").await;

    client.expect("RSET", "250").await;
    client.expect("DATA", "503").await;
    client.send(&["new@example.test"], HELLO).await;

    let message = harness.newest();
    assert_eq!(message.summary.recipients, ["new@example.test"]);
    assert_eq!(message.summary.mailbox, "CLOVERLY");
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
    let core = Core::start(data_dir.path(), free_port(), Arc::new(Recorder::default()))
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
    let core = Core::start(data_dir.path(), port, Arc::new(Recorder::default()))
        .await
        .unwrap();
    assert_taken(&core.change_port(port).await.unwrap(), port);

    drop(other_app);
    let state = core.change_port(port).await.unwrap();

    assert_eq!(state, ServerState::Listening { port });
    Client::connect(port).await;
}

#[tokio::test]
async fn lists_mailboxes_by_name_and_their_own_messages() {
    let harness = Harness::start().await;
    for (username, subject) in [("PROCURA", "One"), ("abdom", "Two"), ("PROCURA", "Three")] {
        let mut client = Client::connect(harness.port).await;
        client.login(username, "").await;
        let data = format!("Subject: {subject}\r\n\r\nHi\r\n");
        client.send(&["a@example.test"], &data).await;
    }

    let mailboxes = harness.core.list_mailboxes().unwrap();
    let names: Vec<_> = mailboxes.iter().map(|mailbox| &mailbox.name).collect();
    assert_eq!(names, ["abdom", "PROCURA"]);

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
        ..harness.core.settings().unwrap()
    };
    harness.core.update_settings(&settings).unwrap();
    let policy = harness.preview().policy;
    assert!(always_blocks(&policy), "{policy}");
    assert!(!policy.contains("http"), "{policy}");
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
    harness.core.mark_read(first_in_shop).unwrap();
    assert_eq!(harness.unread(), counts(1, 1));
    assert_eq!(harness.changes(), 1);

    harness.core.mark_read(first_in_shop).unwrap();
    assert_eq!(harness.changes(), 1, "nothing changed the second time");

    let harness = harness.restart().await;
    assert_eq!(harness.unread(), counts(1, 1));
    let messages = harness.core.list_messages(None).unwrap();
    let read: Vec<_> = messages.iter().map(|message| message.is_read).collect();
    assert_eq!(read, [false, false, true]);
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
    assert_eq!(message.summary.mailbox, "Test");
    let subject = message.summary.subject.as_deref();
    assert_eq!(subject, Some("Test email from Mailwerk"));
    assert_eq!(message.summary.recipients, ["you@example.com"]);
    assert!(message.text.unwrap().contains("is catching mail"));
    assert!(message.html.unwrap().contains("</html>"));
    assert_eq!(harness.recorder.messages.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn the_test_email_needs_a_listening_server() {
    let (_other_app, port) = hold_port();
    let data_dir = tempfile::tempdir().unwrap();
    let recorder = Arc::new(Recorder::default());
    let core = Core::start(data_dir.path(), port, recorder).await.unwrap();

    let result = core.send_test_email().await;

    assert!(matches!(result, Err(CoreError::NotListening)));
    assert_eq!(core.list_messages(None).unwrap(), []);
}
