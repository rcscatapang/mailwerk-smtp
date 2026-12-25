//! Reads the parts of a message out of its raw source.

use std::borrow::Cow;

use mail_parser::{
    decoders::html::html_to_text, AddressList, Message, MessageParser, MessagePart, PartKind,
};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// What the database keeps beside the raw source, so that listing and searching
/// do not read it.
#[derive(Default)]
pub struct StoredFields {
    pub sender: Option<String>,
    pub subject: Option<String>,
    /// The words of the text and HTML bodies, without HTML tags.
    pub body: String,
}

impl StoredFields {
    pub fn parse(raw: &[u8]) -> Self {
        let Some(message) = MessageParser::new().parse(raw) else {
            return Self::default();
        };
        let from = message.from().and_then(|from| from.first());
        let sender = from.and_then(|from| match (from.name(), from.address()) {
            (Some(name), Some(address)) => Some(format!("{name} <{address}>")),
            (Some(only), None) | (None, Some(only)) => Some(only.to_owned()),
            (None, None) => None,
        });
        let html_words = html_body(&message).map(|html| html_to_text(&html));
        let bodies = [text_body(&message), html_words];
        Self {
            sender,
            subject: message.subject().map(str::to_owned),
            body: bodies.into_iter().flatten().collect::<Vec<_>>().join("\n"),
        }
    }
}

/// Everything read from the source when a message is opened. All of it is
/// empty for a source that cannot be parsed.
#[derive(Default)]
pub struct Content {
    pub text: Option<String>,
    pub html: Option<String>,
    pub headers: Vec<Header>,
    pub message_id: Option<String>,
    /// The addresses in the To and Cc headers.
    pub named_recipients: Vec<String>,
}

impl Content {
    pub fn parse(raw: &[u8]) -> Self {
        let Some(message) = MessageParser::new().parse(raw) else {
            return Self::default();
        };
        let headers = message.headers().iter().map(|header| Header {
            name: header.raw_name().to_owned(),
            value: unfold(header.raw_value()),
        });
        let named = message.all_to().chain(message.all_cc());
        Self {
            text: text_body(&message),
            html: html_body(&message),
            headers: headers.collect(),
            message_id: message.message_id().map(str::to_owned),
            named_recipients: named.flat_map(addresses).collect(),
        }
    }
}

/// The parser lists an HTML part as the text body of a message without text,
/// and the other way around, so each body is filtered by what the app sent.
fn is_html(part: &MessagePart) -> bool {
    matches!(part.kind(), PartKind::Html)
}

fn text_body(message: &Message) -> Option<String> {
    join_bodies(message.text_body().filter(|part| !is_html(part)))
}

pub fn html_body(message: &Message) -> Option<String> {
    join_bodies(message.html_body().filter(is_html))
}

fn join_bodies<'m>(parts: impl Iterator<Item = MessagePart<'m>>) -> Option<String> {
    let bodies: Vec<_> = parts
        .filter_map(|part| part.html_utf8().or_else(|| part.text()))
        .map(Cow::into_owned)
        .collect();
    (!bodies.is_empty()).then(|| bodies.join("\n"))
}

fn addresses(list: AddressList) -> Vec<String> {
    list.mailboxes()
        .filter_map(|mailbox| mailbox.address().map(str::to_owned))
        .collect()
}

/// Puts a header that was split over several lines back on one line.
fn unfold(raw_value: &[u8]) -> String {
    String::from_utf8_lossy(raw_value)
        .replace(['\r', '\n'], "")
        .trim()
        .to_owned()
}
