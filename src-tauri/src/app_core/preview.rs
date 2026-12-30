//! Turns a message's HTML into a document that is safe to show.

use mail_parser::{Message, MessageParser};

use super::mime;

/// The URL scheme that serves previews. A document has its own scheme because
/// an inline frame would inherit the app's policy, which blocks remote images.
pub const SCHEME: &str = "preview";

/// What the policy calls [`SCHEME`]. On Windows, Tauri serves a custom scheme
/// from a web address. `tauri.windows.conf.json` has the same address.
const SOURCE: &str = if cfg!(windows) {
    "http://preview.localhost"
} else {
    "preview:"
};

/// Gives an email with light and dark styles the scheme of the preview frame.
/// Without this, the web view takes the default text color from the app's
/// appearance, which can put white text on a white background.
const FOLLOW_FRAME_SCHEME: &str = "<style>\
    @media (prefers-color-scheme:light){:root{color-scheme:light!important}}\
    @media (prefers-color-scheme:dark){:root{color-scheme:dark!important}}\
    </style>";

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
        for link in mime::cid_links(&content_id) {
            html = html.replace(&link, &format!("part/{index}"));
        }
    }
    if !remote_content {
        html = without_link_tags(&html);
    }
    if supports_both_schemes(&html) {
        // At the end, because a style before the doctype changes the layout.
        html.push_str(FOLLOW_FRAME_SCHEME);
    }
    Some(Resource {
        content_type: "text/html; charset=utf-8".to_owned(),
        policy: policy(remote_content),
        body: html.into_bytes(),
    })
}

/// Turns each `<link>` into a `<meta>`, which ignores its attributes. The policy
/// blocks what a `<link>` loads, but `rel="preconnect"` still opens a connection.
fn without_link_tags(html: &str) -> String {
    const LINK: &str = "<link";
    let lowercase = html.to_ascii_lowercase();
    let mut kept = String::with_capacity(html.len());
    let mut end = 0;
    for (start, _) in lowercase.match_indices(LINK) {
        kept.push_str(&html[end..start]);
        kept.push_str("<meta");
        end = start + LINK.len();
    }
    kept.push_str(&html[end..]);
    kept
}

/// Whether a `<meta>` tag or a style declares `color-scheme: light dark`. A
/// `prefers-color-scheme` query alone does not change the default colors.
fn supports_both_schemes(html: &str) -> bool {
    let html = html.to_lowercase();
    // Each piece is at most one tag or one CSS declaration.
    html.split(['<', '>', '{', '}', ';']).any(|piece| {
        let mut words = piece.split(|c: char| !c.is_alphanumeric() && c != '-');
        words.any(|word| word == "color-scheme")
            && piece.contains("light")
            && piece.contains("dark")
    })
}

/// A file that the HTML can embed. `None` for any other part.
pub fn part(raw: &[u8], index: usize) -> Option<Resource> {
    let message = MessageParser::new().parse(raw)?;
    let part = message.parts().nth(index)?;
    part.content_id()?;
    Some(Resource {
        content_type: mime::content_type(&part),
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
        "default-src 'none'; img-src {SOURCE} data:{remote}; font-src data:{remote}; \
         style-src 'unsafe-inline'{remote}; form-action 'none'; base-uri 'none'"
    )
}
