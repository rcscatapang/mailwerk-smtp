//! Turns a message's HTML into a document that is safe to show.

use mail_parser::{Message, MessageParser};

use super::mime;

/// The URL scheme that serves previews. A document has its own scheme because
/// an inline frame would inherit the app's policy, which blocks remote images.
pub const SCHEME: &str = "preview";

/// A document or a file, ready to be served with `policy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub content_type: String,
    /// The Content-Security-Policy header.
    pub policy: String,
    pub body: Vec<u8>,
}

/// The HTML body, with `cid:` links pointing at `part/<index>`. `None` when
/// the message has no HTML.
pub fn document(raw: &[u8], remote_content: bool) -> Option<Resource> {
    let message = MessageParser::new().parse(raw)?;
    let mut html = mime::html_body(&message)?;
    for (content_id, index) in embedded_parts(&message) {
        // An "@" in a link may be written as "%40".
        for written in [content_id.replace('@', "%40"), content_id] {
            html = html.replace(&format!("cid:{written}"), &format!("part/{index}"));
        }
    }
    Some(Resource {
        content_type: "text/html; charset=utf-8".to_owned(),
        policy: policy(remote_content),
        body: html.into_bytes(),
    })
}

/// A file that the HTML can embed. `None` for any other part.
pub fn part(raw: &[u8], index: usize) -> Option<Resource> {
    let message = MessageParser::new().parse(raw)?;
    let part = message.parts().nth(index)?;
    part.content_id()?;
    let content_type = part.content_type()?;
    let subtype = content_type.subtype().unwrap_or_default();
    Some(Resource {
        content_type: format!("{}/{subtype}", content_type.ctype()),
        policy: policy(false),
        body: part.decoded().into_owned(),
    })
}

/// Longest Content-ID first, so that `logo` does not match inside `logo2`.
fn embedded_parts(message: &Message) -> Vec<(String, usize)> {
    let mut parts: Vec<_> = message
        .parts()
        .enumerate()
        .filter_map(|(index, part)| Some((part.content_id()?.to_owned(), index)))
        .collect();
    parts.sort_by_key(|(content_id, _)| std::cmp::Reverse(content_id.len()));
    parts
}

/// `default-src 'none'` blocks scripts, frames, and requests. The rest allows
/// what an email needs to look right.
fn policy(remote_content: bool) -> String {
    let remote = if remote_content { " https: http:" } else { "" };
    format!(
        "default-src 'none'; img-src {SCHEME}: data:{remote}; font-src data:{remote}; \
         style-src 'unsafe-inline'{remote}; form-action 'none'; base-uri 'none'"
    )
}
