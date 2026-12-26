//! Lists the links in a message, and checks them when asked.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    error::Error,
    sync::Arc,
    time::Duration,
};

use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        states::RawKind, BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer,
    },
};
use reqwest::{redirect, Client, Method, StatusCode, Url};
use serde::Serialize;
use tokio::{sync::Semaphore, task::JoinSet, time::timeout};

const MAX_REDIRECTS: usize = 5;

const TIMEOUT: Duration = Duration::from_secs(10);

const MAX_CHECKS_AT_ONCE: usize = 8;

/// Some sites refuse requests that have no user agent.
const USER_AGENT: &str = "Mozilla/5.0 (compatible; link check)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    /// Empty when the link has no text, such as an image without a
    /// description.
    pub text: String,
    /// As written in the message.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckedLink {
    pub url: String,
    pub result: LinkResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum LinkResult {
    Working { code: u16 },
    Broken { code: u16 },
    Unreachable { reason: String },
}

/// The links of the HTML in order, or of the text when there is no HTML.
/// Links within the message, such as `#top`, are left out.
pub fn list(html: Option<&str>, text: Option<&str>) -> Vec<Link> {
    match html {
        Some(html) => in_html(html),
        None => in_text(text.unwrap_or_default()),
    }
}

fn in_html(html: &str) -> Vec<Link> {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(LinkCollector::default(), Default::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let mut links = tokenizer.sink.links.into_inner();
    for link in &mut links {
        let words: Vec<_> = link.text.split_whitespace().collect();
        link.text = words.join(" ");
    }
    links
}

#[derive(Default)]
struct LinkCollector {
    links: RefCell<Vec<Link>>,
    /// Whether text belongs to the last link.
    is_inside: Cell<bool>,
}

impl LinkCollector {
    fn start_tag(&self, tag: &Tag) {
        let attribute = |name: &str| {
            let mut attributes = tag.attrs.iter();
            let found = attributes.find(|attribute| &*attribute.name.local == name);
            found.map(|attribute| attribute.value.trim().to_owned())
        };
        match &*tag.name {
            "a" | "area" => {
                let url = attribute("href").filter(|url| !url.is_empty() && !url.starts_with('#'));
                self.is_inside.set(&*tag.name == "a" && url.is_some());
                if let Some(url) = url {
                    let text = attribute("alt").unwrap_or_default();
                    self.links.borrow_mut().push(Link { text, url });
                }
            }
            "img" => self.add_text(&format!(" {} ", attribute("alt").unwrap_or_default())),
            _ => {}
        }
    }

    fn add_text(&self, text: &str) {
        if !self.is_inside.get() {
            return;
        }
        if let Some(link) = self.links.borrow_mut().last_mut() {
            link.text.push_str(text);
        }
    }
}

impl TokenSink for LinkCollector {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                self.start_tag(&tag);
                // The contents of these are not HTML.
                match &*tag.name {
                    "style" => return TokenSinkResult::RawData(RawKind::Rawtext),
                    "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
                    _ => {}
                }
            }
            Token::TagToken(tag) if &*tag.name == "a" => {
                self.is_inside.set(false);
            }
            // Keeps "<br>" and "</td>" from joining two words.
            Token::TagToken(_) => self.add_text(" "),
            Token::CharacterTokens(text) => self.add_text(&text),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn in_text(text: &str) -> Vec<Link> {
    text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"'))
        .filter_map(|word| {
            let start = word.find("https://").or_else(|| word.find("http://"))?;
            let url = without_punctuation(&word[start..]);
            Some(Link {
                text: String::new(),
                url: url.to_owned(),
            })
        })
        .collect()
}

/// Drops the punctuation of the sentence around a link. A ")" stays if the
/// link has the matching "(".
fn without_punctuation(url: &str) -> &str {
    let mut url = url;
    let opened = url.matches('(').count();
    let mut closed = url.matches(')').count();
    while let Some(last) = url.chars().last() {
        let is_punctuation = match last {
            ')' => closed > opened,
            _ => matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | ']' | '*'),
        };
        if !is_punctuation {
            break;
        }
        if last == ')' {
            closed -= 1;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
    url
}

/// Requests each distinct web address once. Other links, such as `mailto:`,
/// have no result.
pub async fn check(links: &[Link]) -> reqwest::Result<Vec<CheckedLink>> {
    let client = Client::builder()
        .user_agent(USER_AGENT)
        .referer(false)
        .redirect(redirect::Policy::limited(MAX_REDIRECTS))
        .build()?;
    let mut urls_by_address: HashMap<Url, Vec<String>> = HashMap::new();
    for link in links {
        let Some(address) = web_address(&link.url) else {
            continue;
        };
        let urls = urls_by_address.entry(address).or_default();
        if !urls.contains(&link.url) {
            urls.push(link.url.clone());
        }
    }

    let slots = Arc::new(Semaphore::new(MAX_CHECKS_AT_ONCE));
    let mut checks = JoinSet::new();
    for (address, urls) in urls_by_address {
        let (client, slots) = (client.clone(), slots.clone());
        checks.spawn(async move {
            let _slot = slots.acquire_owned().await;
            (urls, check_one(&client, address).await)
        });
    }
    let mut checked = Vec::new();
    for (urls, result) in checks.join_all().await {
        checked.extend(urls.into_iter().map(|url| CheckedLink {
            url,
            result: result.clone(),
        }));
    }
    Ok(checked)
}

/// Without the `#fragment`, which is never sent to the server.
fn web_address(url: &str) -> Option<Url> {
    let mut url = Url::parse(url).ok()?;
    url.set_fragment(None);
    ["http", "https"].contains(&url.scheme()).then_some(url)
}

async fn check_one(client: &Client, address: Url) -> LinkResult {
    match timeout(TIMEOUT, request(client, address)).await {
        Ok(Ok(code)) if code.is_client_error() || code.is_server_error() => LinkResult::Broken {
            code: code.as_u16(),
        },
        Ok(Ok(code)) => LinkResult::Working {
            code: code.as_u16(),
        },
        Ok(Err(error)) => LinkResult::Unreachable {
            reason: describe(&error),
        },
        Err(_) => LinkResult::Unreachable {
            reason: format!("no reply within {} seconds", TIMEOUT.as_secs()),
        },
    }
}

/// Asks for the headers only, unless the server does not support that.
async fn request(client: &Client, address: Url) -> reqwest::Result<StatusCode> {
    let head = client.request(Method::HEAD, address.clone()).send().await?;
    match head.status() {
        StatusCode::METHOD_NOT_ALLOWED | StatusCode::NOT_IMPLEMENTED => {
            Ok(client.get(address).send().await?.status())
        }
        status => Ok(status),
    }
}

/// The innermost error has the reason, such as "Connection refused".
fn describe(error: &reqwest::Error) -> String {
    if error.is_redirect() {
        return format!("more than {MAX_REDIRECTS} redirects");
    }
    let mut cause: &dyn Error = error;
    while let Some(source) = cause.source() {
        cause = source;
    }
    cause.to_string()
}
