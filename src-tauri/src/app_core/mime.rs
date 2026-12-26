//! Reads the parts of a message out of its raw source.

use std::borrow::Cow;

use mail_parser::{
    decoders::html::html_to_text, AddressList, Mailbox, Message, MessageParser, MessagePart,
    PartKind,
};
use serde::Serialize;

use super::file_name;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    /// Identifies the part within its message.
    pub part: u32,
    /// Safe to use as a file name, and different from the message's others.
    pub name: String,
    pub content_type: String,
    pub size: usize,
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
        let sender = from.and_then(name_and_address);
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
    pub attachments: Vec<Attachment>,
    pub message_id: Option<String>,
    /// The Date header, in ISO 8601.
    pub sent_at: Option<String>,
    /// The To header, with names.
    pub to: Vec<String>,
    /// The Cc header, with names.
    pub cc: Vec<String>,
    /// The Reply-To header, with names.
    pub reply_to: Vec<String>,
    /// The addresses in the To and Cc headers.
    pub named_recipients: Vec<String>,
    /// The links of the List-Unsubscribe header.
    pub unsubscribe_links: Vec<String>,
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
        let date = message.date().filter(|date| date.is_valid());
        Self {
            text: text_body(&message),
            html: html_body(&message),
            headers: headers.collect(),
            attachments: attachments(&message),
            message_id: message.message_id().map(str::to_owned),
            sent_at: date.map(|date| date.to_rfc3339()),
            to: message.all_to().flat_map(names_and_addresses).collect(),
            cc: message.all_cc().flat_map(names_and_addresses).collect(),
            reply_to: message
                .reply_to()
                .map(names_and_addresses)
                .unwrap_or_default(),
            named_recipients: named.flat_map(addresses).collect(),
            unsubscribe_links: message
                .list_unsubscribe()
                .map(addresses)
                .unwrap_or_default(),
        }
    }
}

/// The files of a message, without the images that its HTML shows.
fn attachments(message: &Message) -> Vec<Attachment> {
    let html = html_body(message).unwrap_or_default();
    let is_embedded = |part: &MessagePart| {
        let links = part.content_id().map(cid_links);
        links.is_some_and(|links| links.iter().any(|link| html.contains(link)))
    };
    let mut names = Vec::new();
    let mut attachments = Vec::new();
    for part in message.attachments().filter(|part| !is_embedded(part)) {
        let content_type = content_type(&part);
        let name = file_name::for_attachment(part.attachment_name(), &content_type);
        let name = file_name::unique(name, &names);
        names.push(name.clone());
        attachments.push(Attachment {
            part: part.id(),
            name,
            content_type,
            size: part.decoded_len(),
        });
    }
    attachments
}

/// An attachment's bytes as they were before the app encoded them.
pub fn attachment_bytes(raw: &[u8], part: u32) -> Option<Vec<u8>> {
    let message = MessageParser::new().parse(raw)?;
    let part = message.attachments().find(|other| other.id() == part)?;
    Some(part.decoded().into_owned())
}

/// Both ways that HTML can link to an embedded part. An "@" may be written as
/// "%40".
pub fn cid_links(content_id: &str) -> [String; 2] {
    [
        format!("cid:{content_id}"),
        format!("cid:{}", content_id.replace('@', "%40")),
    ]
}

/// In lower case and without parameters.
pub fn content_type(part: &MessagePart) -> String {
    let Some(content_type) = part.content_type() else {
        return "application/octet-stream".to_owned();
    };
    let subtype = content_type.subtype().unwrap_or_default();
    format!("{}/{subtype}", content_type.ctype()).to_lowercase()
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

/// `None` when there is nothing to show, such as for an empty HTML part.
fn join_bodies<'m>(parts: impl Iterator<Item = MessagePart<'m>>) -> Option<String> {
    let bodies: Vec<_> = parts
        .filter_map(|part| part.html_utf8().or_else(|| part.text()))
        .map(Cow::into_owned)
        .collect();
    Some(bodies.join("\n")).filter(|body| !body.trim().is_empty())
}

fn addresses(list: AddressList) -> Vec<String> {
    list.mailboxes()
        .filter_map(|mailbox| mailbox.address().map(str::to_owned))
        .collect()
}

fn names_and_addresses(list: AddressList) -> Vec<String> {
    list.mailboxes().filter_map(name_and_address).collect()
}

/// Such as `Shop <shop@example.com>`, or only the part that is there.
fn name_and_address(mailbox: Mailbox) -> Option<String> {
    match (mailbox.name(), mailbox.address()) {
        (Some(name), Some(address)) => Some(format!("{name} <{address}>")),
        (Some(only), None) | (None, Some(only)) => Some(only.to_owned()),
        (None, None) => None,
    }
}

/// Puts a header that was split over several lines back on one line.
fn unfold(raw_value: &[u8]) -> String {
    String::from_utf8_lossy(raw_value)
        .replace(['\r', '\n'], "")
        .trim()
        .to_owned()
}
