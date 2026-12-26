//! Looks for mistakes in a message, and for HTML and CSS that email clients do
//! not support. Sends no requests.

use std::{collections::HashSet, net::IpAddr, sync::LazyLock};

use reqwest::Url;
use serde::{Deserialize, Serialize};

use super::{
    html_features::{self, HtmlFeatures},
    links::Link,
    mime::Content,
};

/// An email with a large image and less text than this counts as image-only. A
/// footer with a name and a postal address is shorter.
const MIN_TEXT_WITH_LARGE_IMAGE: usize = 100;

/// The same for an image that is small or has no width, such as a logo above
/// "Your code: 123456".
const MIN_TEXT_WITH_IMAGE: usize = 10;

/// A word with one of these endings is read as a web address even without
/// `https://` or `www.`. Leaves out endings that are also file types or words,
/// such as `.md` and `.it`.
const SITE_ENDINGS: [&str; 34] = [
    "com", "net", "org", "edu", "gov", "io", "co", "app", "dev", "ai", "info", "biz", "shop",
    "store", "online", "site", "xyz", "uk", "de", "fr", "es", "nl", "eu", "ca", "au", "jp", "br",
    "ph", "sg", "ch", "se", "dk", "ie", "nz",
];

/// Under a country, these come before the name of the site, as in `co.uk`.
const SHARED_NAMES: [&str; 7] = ["co", "com", "org", "net", "gov", "ac", "edu"];

/// Endings of host names that work only on this computer or its network.
const LOCAL_ENDINGS: [&str; 3] = [".test", ".local", ".localhost"];

/// Written by `scripts/update-client-support.js`.
static CLIENT_SUPPORT: LazyLock<ClientSupport> = LazyLock::new(|| {
    serde_json::from_str(include_str!("client_support.json"))
        .expect("client_support.json has the shape that the script writes")
});

pub static KNOWN_KEYS: LazyLock<HashSet<&str>> = LazyLock::new(|| {
    let features = CLIENT_SUPPORT.features.iter();
    features
        .flat_map(|feature| feature.keys.iter().map(String::as_str))
        .collect()
});

#[derive(Deserialize)]
struct ClientSupport {
    updated: String,
    features: Vec<Feature>,
}

/// A feature that at least one email client does not support.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Feature {
    pub title: String,
    /// Its page on caniemail.com.
    pub url: String,
    pub advice: String,
    #[serde(skip_serializing)]
    keys: Vec<String>,
    /// Such as "Gmail" or "Outlook (classic Windows)".
    pub unsupported: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub problems: Vec<Problem>,
    /// The ones that the most clients lack come first.
    pub unsupported_features: Vec<&'static Feature>,
    /// The date of the client data, such as "2026-09-16".
    pub support_updated: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Problem {
    pub level: Level,
    pub title: &'static str,
    pub advice: &'static str,
    /// What in the message has the problem. Empty when it is the whole message.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Warning,
    /// Fine in some emails, or during local development.
    Note,
}

impl Problem {
    fn warning(title: &'static str, advice: &'static str) -> Self {
        Self {
            level: Level::Warning,
            title,
            advice,
            examples: Vec::new(),
        }
    }

    fn note(title: &'static str, advice: &'static str) -> Self {
        Self {
            level: Level::Note,
            ..Self::warning(title, advice)
        }
    }
}

pub fn run(content: &Content, links: &[Link]) -> Checks {
    let html = content.html.as_deref().unwrap_or_default();
    let features = html_features::find(html, &KNOWN_KEYS);
    Checks {
        problems: problems(content, links, &features),
        unsupported_features: unsupported(&features.keys),
        support_updated: &CLIENT_SUPPORT.updated,
    }
}

fn problems(content: &Content, links: &[Link], features: &HtmlFeatures) -> Vec<Problem> {
    let has_header = |name: &str| {
        let mut headers = content.headers.iter();
        headers.any(|header| header.name.eq_ignore_ascii_case(name))
    };
    let mut problems = Vec::new();

    if content.html.is_some() && content.text.is_none() {
        problems.push(Problem::warning(
            "No plain text version",
            "Send a text body with the HTML. Spam filters look for one, and some people read \
             only text.",
        ));
    }
    if !has_header("Date") {
        problems.push(Problem::warning(
            "No Date header",
            "Spam filters expect one. Set it in the app, or check that your mail provider adds it.",
        ));
    }
    if !has_header("Message-ID") {
        problems.push(Problem::warning(
            "No Message-ID header",
            "Spam filters expect one. Set it in the app, or check that your mail provider adds it.",
        ));
    }
    let misleading = links.iter().filter(|link| is_misleading(link));
    let misleading =
        distinct(misleading.map(|Link { text, url }| format!("\"{text}\" opens {url}")));
    if !misleading.is_empty() {
        let problem = Problem::warning(
            "A link shows one site and opens another",
            "Spam filters read this as phishing. Use words as the link text, or show the address \
             that opens. Click tracking can also cause this.",
        );
        problems.push(Problem {
            examples: misleading,
            ..problem
        });
    }
    if is_image_only(features) {
        problems.push(Problem::warning(
            "Almost no text beside the images",
            "Put the message in text. Many email clients hide images at first, and spam filters \
             cannot read them.",
        ));
    }
    let addresses = links.iter().map(|link| &link.url).chain(&features.images);
    let local = distinct(addresses.filter(|url| is_local(url)).cloned());
    if !local.is_empty() {
        let problem = Problem::note(
            "Addresses that work only on this computer or network",
            "This is normal during development. In production, set the app's address, such as \
             APP_URL in Laravel.",
        );
        problems.push(Problem {
            examples: local,
            ..problem
        });
    }
    if !has_header("List-Unsubscribe") {
        problems.push(Problem::note(
            "No List-Unsubscribe header",
            "Newsletters and other bulk mail need one. Receipts, password resets, and similar \
             mail do not.",
        ));
    }
    problems
}

fn distinct(items: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    items.filter(|item| seen.insert(item.clone())).collect()
}

fn unsupported(keys: &HashSet<&str>) -> Vec<&'static Feature> {
    let features = CLIENT_SUPPORT.features.iter();
    let mut used: Vec<_> = features
        .filter(|feature| feature.keys.iter().any(|key| keys.contains(key.as_str())))
        .collect();
    used.sort_by_key(|feature| std::cmp::Reverse(feature.unsupported.len()));
    used
}

fn is_image_only(features: &HtmlFeatures) -> bool {
    let enough = if features.has_large_image {
        MIN_TEXT_WITH_LARGE_IMAGE
    } else {
        MIN_TEXT_WITH_IMAGE
    };
    features.has_image && features.text_length < enough
}

/// Whether the link's text names other sites, and not the one that opens.
fn is_misleading(link: &Link) -> bool {
    let Some(opened) = web_host(&link.url).filter(|host| !is_local_host(host)) else {
        return false;
    };
    let words = link.text.split_whitespace();
    let shown: Vec<_> = words.filter_map(shown_host).collect();
    !shown.is_empty() && shown.iter().all(|host| site(host) != site(&opened))
}

/// The host of a word that is a web address.
fn shown_host(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    if word.contains("://") {
        return web_host(word);
    }
    let host = word.split(['/', ':', '?', '#']).next()?.to_lowercase();
    let (_, ending) = host.rsplit_once('.')?;
    let is_address = host.starts_with("www.") || SITE_ENDINGS.contains(&ending);
    if !is_address || host.contains('@') {
        return None;
    }
    web_host(&format!("https://{host}"))
}

/// The host without its subdomains: `shop.co.uk` for `www.shop.co.uk`.
fn site(host: &str) -> &str {
    let mut labels = host.rsplit('.');
    let (last, second) = (labels.next(), labels.next());
    let is_country = last.is_some_and(|label| label.len() == 2);
    let is_shared = is_country && second.is_some_and(|label| SHARED_NAMES.contains(&label));
    let dots = if is_shared { 2 } else { 1 };
    match host.rmatch_indices('.').nth(dots) {
        Some((index, _)) => &host[index + 1..],
        None => host,
    }
}

fn web_host(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let is_web = ["http", "https"].contains(&url.scheme());
    url.host_str().filter(|_| is_web).map(str::to_owned)
}

fn is_local(url: &str) -> bool {
    web_host(url).is_some_and(|host| is_local_host(&host))
}

fn is_local_host(host: &str) -> bool {
    match host.trim_matches(['[', ']']).parse() {
        Ok(IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_unspecified(),
        Ok(IpAddr::V6(ip)) => ip.is_loopback() || ip.is_unspecified(),
        Err(_) => !host.contains('.') || LOCAL_ENDINGS.iter().any(|end| host.ends_with(end)),
    }
}
