//! Sends the test email the way a project would: over SMTP.

use std::{io, time::Duration};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

use super::HOST;

const TIMEOUT: Duration = Duration::from_secs(10);

/// Names the mailbox that the test email goes to.
const USERNAME: &str = "Test";

/// The message does not name the last one, so it shows as Bcc.
const RECIPIENTS: [&str; 3] = ["you@example.com", "copy@example.com", "bcc@example.com"];

const MESSAGE: &str = include_str!("test_email.eml");

pub async fn send(port: u16) -> io::Result<()> {
    timeout(TIMEOUT, talk(port)).await?
}

async fn talk(port: u16) -> io::Result<()> {
    let mut stream = BufReader::new(TcpStream::connect((HOST, port)).await?);
    let credentials = BASE64.encode(format!("\0{USERNAME}\0password"));
    let date = Utc::now().to_rfc2822();
    let message = format!("Date: {date}\n{}", MESSAGE.replace("\r\n", "\n"));
    let message = message.replace('\n', "\r\n");

    expect(&mut stream, "220").await?;
    command(&mut stream, "EHLO localhost", "250").await?;
    command(&mut stream, &format!("AUTH PLAIN {credentials}"), "235").await?;
    command(&mut stream, "MAIL FROM:<hello@example.com>", "250").await?;
    for recipient in RECIPIENTS {
        command(&mut stream, &format!("RCPT TO:<{recipient}>"), "250").await?;
    }
    command(&mut stream, "DATA", "354").await?;
    command(&mut stream, &format!("{message}\r\n."), "250").await?;
    command(&mut stream, "QUIT", "221").await
}

async fn command(stream: &mut BufReader<TcpStream>, line: &str, code: &str) -> io::Result<()> {
    stream.write_all(format!("{line}\r\n").as_bytes()).await?;
    expect(stream, code).await
}

/// Reads one reply, which can have several lines.
async fn expect(stream: &mut BufReader<TcpStream>, code: &str) -> io::Result<()> {
    loop {
        let mut line = String::new();
        stream.read_line(&mut line).await?;
        if !line.starts_with(code) {
            let reply = line.trim_end();
            return Err(io::Error::other(format!("the server replied {reply:?}")));
        }
        // Every line but the last has a "-" after the code.
        if line.as_bytes().get(code.len()) != Some(&b'-') {
            return Ok(());
        }
    }
}
