//! Every test sends real SMTP over TCP and reads the result through [`Core`].

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use tempfile::TempDir;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

use super::{Core, EventSink, Message, MessageSummary, ServerState};

const REPLY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Recorder(Mutex<Vec<MessageSummary>>);

impl EventSink for Recorder {
    fn message_stored(&self, message: &MessageSummary) {
        self.0.lock().unwrap().push(message.clone());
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
        let id = self.core.list_messages().unwrap()[0].id;
        self.core.open_message(id).unwrap().unwrap()
    }

    fn mailboxes(&self) -> Vec<String> {
        let messages = self.core.list_messages().unwrap();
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
        self.expect("MAIL FROM:<app@example.test>", "250").await;
        for recipient in recipients {
            self.expect(&format!("RCPT TO:<{recipient}>"), "250").await;
        }
        self.expect("DATA", "354").await;
        self.expect(&format!("{data}."), "250").await;
    }
}

fn free_port() -> u16 {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().port()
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
    assert_eq!(String::from_utf8(message.raw).unwrap(), expected);
    assert_eq!(message.envelope_from, "app@example.test");
    assert_eq!(
        message.envelope_to,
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
    assert!(message.raw.is_empty());
    assert_eq!(message.summary.sender, "app@example.test");
    assert_eq!(message.summary.subject, None);
}

#[tokio::test]
async fn reports_each_stored_message() {
    let harness = Harness::start().await;
    let mut client = Client::connect(harness.port).await;

    client.send(&["a@example.test"], HELLO).await;
    client.send(&["b@example.test"], HELLO).await;

    let mut reported = harness.recorder.0.lock().unwrap().clone();
    reported.reverse();
    assert_eq!(reported.len(), 2);
    assert_eq!(reported, harness.core.list_messages().unwrap());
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
    let other_app = std::net::TcpListener::bind("[::]:0").unwrap();
    let port = other_app.local_addr().unwrap().port();
    let data_dir = tempfile::tempdir().unwrap();

    let core = Core::start(data_dir.path(), port, Arc::new(Recorder::default()))
        .await
        .unwrap();

    assert_eq!(core.server_state(), ServerState::PortTaken { port });
}
