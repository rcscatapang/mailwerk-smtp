//! Finds the HTML and CSS features that an email uses. Each has a key such as
//! `property:gap`, which `client_support.json` lists too.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
};

use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        states::RawKind, BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer,
    },
};

/// No CSS property is longer. A malformed style sheet can hold a very long one.
const MAX_PROPERTY_LENGTH: usize = 64;

/// At least this wide, in pixels, an image is a picture and not a logo.
const LARGE_IMAGE: f32 = 300.0;

/// At most this wide, an image only counts who opened the email.
const TRACKING_IMAGE: f32 = 2.0;

pub struct HtmlFeatures {
    known: &'static HashSet<&'static str>,
    /// Those of the known keys that the email uses.
    pub keys: HashSet<&'static str>,
    /// The address of each image that is not within the HTML.
    pub images: Vec<String>,
    pub has_image: bool,
    pub has_large_image: bool,
    /// The bytes of the letters and digits outside links. Bytes, because one
    /// Japanese character says more than one Latin letter.
    pub text_length: usize,
}

pub fn find(html: &str, known: &'static HashSet<&'static str>) -> HtmlFeatures {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let tokenizer = Tokenizer::new(FeatureCollector::new(known), Default::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let collector = tokenizer.sink;
    let mut features = collector.features.into_inner();
    features.add_css(&collector.css.into_inner());
    features
}

struct FeatureCollector {
    features: RefCell<HtmlFeatures>,
    /// The contents of every `<style>`.
    css: RefCell<String>,
    is_in_style: Cell<bool>,
    /// In a link, or in an element that shows no text in the email.
    is_in_other_text: Cell<bool>,
}

impl FeatureCollector {
    fn new(known: &'static HashSet<&'static str>) -> Self {
        Self {
            features: RefCell::new(HtmlFeatures {
                known,
                keys: HashSet::new(),
                images: Vec::new(),
                has_image: false,
                has_large_image: false,
                text_length: 0,
            }),
            css: RefCell::default(),
            is_in_style: Cell::default(),
            is_in_other_text: Cell::default(),
        }
    }
}

impl TokenSink for FeatureCollector {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                self.features.borrow_mut().add_tag(&tag);
                if ["a", "title", "script"].contains(&&*tag.name) {
                    self.is_in_other_text.set(true);
                }
                // The contents of these are not HTML.
                match &*tag.name {
                    "style" => {
                        self.is_in_style.set(true);
                        return TokenSinkResult::RawData(RawKind::Rawtext);
                    }
                    "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
                    _ => {}
                }
            }
            Token::TagToken(tag) if &*tag.name == "style" => {
                self.is_in_style.set(false);
                self.css.borrow_mut().push('\n');
            }
            Token::TagToken(tag) if ["a", "title", "script"].contains(&&*tag.name) => {
                self.is_in_other_text.set(false);
            }
            Token::CharacterTokens(text) if self.is_in_style.get() => {
                self.css.borrow_mut().push_str(&text);
            }
            Token::CharacterTokens(text) if !self.is_in_other_text.get() => {
                let letters = text.chars().filter(|c| c.is_alphanumeric());
                self.features.borrow_mut().text_length +=
                    letters.map(char::len_utf8).sum::<usize>();
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

impl HtmlFeatures {
    fn add(&mut self, kind: &str, name: &str) {
        if let Some(key) = self.known.get(format!("{kind}:{name}").as_str()) {
            self.keys.insert(key);
        }
    }

    fn add_tag(&mut self, tag: &Tag) {
        let name = &*tag.name;
        let attribute = |name: &str| {
            let mut attributes = tag.attrs.iter();
            let found = attributes.find(|attribute| &*attribute.name.local == name);
            found.map(|attribute| attribute.value.trim().to_owned())
        };
        self.add("element", name);
        for attribute in &tag.attrs {
            self.add("attribute", &attribute.name.local);
        }
        if let Some(style) = attribute("style") {
            self.add_css(&style);
        }
        let default_type = match name {
            "input" => Some("text"),
            "button" => Some("submit"),
            _ => None,
        };
        if let Some(default_type) = default_type {
            let kind = attribute("type").unwrap_or_else(|| default_type.to_owned());
            self.add("type", &format!("{name}:{}", kind.to_lowercase()));
        }
        if name == "link" {
            for relation in attribute("rel").unwrap_or_default().split_whitespace() {
                self.add("link", &relation.to_lowercase());
            }
        }
        if name == "img" {
            if let Some(address) = attribute("src") {
                self.add("image", &image_format(&address));
                if !address.starts_with("data:") {
                    self.images.push(address);
                }
            }
            let style = attribute("style").unwrap_or_default();
            let width = attribute("width").or_else(|| style_width(&style));
            let width = width.as_deref().and_then(pixels);
            self.has_image |= width.is_none_or(|width| width > TRACKING_IMAGE);
            self.has_large_image |= width.is_some_and(|width| width >= LARGE_IMAGE);
        }
    }

    /// Reads a style sheet, or the declarations of a `style` attribute. The
    /// parts before a `{` are selectors and at-rules, and the others are
    /// declarations.
    fn add_css(&mut self, css: &str) {
        let css = without_comments(css);
        let mut start = 0;
        let mut quote = None;
        // A `;` in parentheses belongs to an address, such as a `data:` one.
        let mut is_in_parentheses = false;
        for (index, c) in css.char_indices() {
            if let Some(open) = quote {
                // A line break ends a string that was not closed.
                if c == open || c == '\n' {
                    quote = None;
                }
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '(' => is_in_parentheses = true,
                ')' => is_in_parentheses = false,
                '{' => {
                    self.add_rule(&css[start..index]);
                    start = index + 1;
                }
                ';' if is_in_parentheses => {}
                ';' | '}' => {
                    self.add_declaration(&css[start..index]);
                    start = index + 1;
                    is_in_parentheses = false;
                }
                _ => {}
            }
        }
        self.add_declaration(&css[start..]);
    }

    fn add_rule(&mut self, rule: &str) {
        let rule = rule.trim().to_lowercase();
        if rule.starts_with('@') {
            self.add_at_rule(&rule);
            return;
        }
        for after_colon in rule.split(':').skip(1) {
            self.add("pseudo", first_word(after_colon));
        }
        let mut depth = 0;
        for c in rule.chars() {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                '>' | '+' | '~' if depth == 0 => self.add("selector", &c.to_string()),
                _ => {}
            }
        }
    }

    fn add_at_rule(&mut self, rule: &str) {
        let name = first_word(&rule[1..]);
        self.add("at", name);
        if name == "media" {
            for condition in rule.split('(').skip(1) {
                let condition = first_word(condition.trim_start());
                let condition = condition.replacen("min-", "", 1).replacen("max-", "", 1);
                self.add("media", &condition);
            }
        }
    }

    fn add_declaration(&mut self, declaration: &str) {
        let declaration = declaration.trim().to_lowercase();
        if declaration.starts_with('@') {
            self.add_at_rule(&declaration);
            return;
        }
        let Some((property, value)) = declaration.split_once(':') else {
            return;
        };
        let property = property.trim_end();
        if property.len() > MAX_PROPERTY_LENGTH {
            return;
        }
        self.add("property", property);
        self.add_value(property, value);
    }

    fn add_value(&mut self, property: &str, value: &str) {
        let mut rest = value;
        while let Some(c) = rest.chars().next() {
            if !is_word_character(c) {
                rest = &rest[c.len_utf8()..];
                if c == '"' || c == '\'' {
                    rest = after(rest, c);
                }
                continue;
            }
            let word = first_word(rest);
            rest = &rest[word.len()..];
            if word == "url" {
                rest = after(rest, ')');
            } else if rest.starts_with('(') {
                self.add("function", word);
            } else if let Some(unit) = unit(word) {
                self.add("unit", unit);
            } else {
                self.add("word", word);
                self.add("value", &format!("{property}:{word}"));
            }
        }
    }
}

/// Also drops the `<!--` and `-->` that some emails put around their CSS.
fn without_comments(css: &str) -> String {
    let mut kept = String::with_capacity(css.len());
    let mut rest = css;
    while let Some((before, comment)) = rest.split_once("/*") {
        kept.push_str(before);
        rest = comment.split_once("*/").map_or("", |(_, after)| after);
    }
    kept.push_str(rest);
    kept.replace("<!--", "").replace("-->", "")
}

fn is_word_character(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '#' | '%')
}

/// Empty if `text` starts with something else.
fn first_word(text: &str) -> &str {
    let end = text.find(|c| !is_word_character(c));
    &text[..end.unwrap_or(text.len())]
}

/// What follows the first `end`. Empty if there is none.
fn after(text: &str, end: char) -> &str {
    text.split_once(end).map_or("", |(_, after)| after)
}

/// The unit of a number, such as `px`. `None` for a word that is no number.
fn unit(word: &str) -> Option<&str> {
    let number = word.trim_start_matches('-').trim_start_matches('.');
    let is_number = number.starts_with(|c: char| c.is_ascii_digit());
    is_number.then(|| number.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.'))
}

fn style_width(style: &str) -> Option<String> {
    let mut declarations = style.split(';').filter_map(|d| d.split_once(':'));
    let width = declarations.find(|(name, _)| name.trim().eq_ignore_ascii_case("width"));
    width.map(|(_, value)| value.trim().to_owned())
}

/// Reads a width such as `600`, `600px`, or `100%`, which is a share of the
/// usual 600 pixels of an email.
fn pixels(width: &str) -> Option<f32> {
    let end = width.find(|c: char| !c.is_ascii_digit() && c != '.');
    let number: f32 = width[..end.unwrap_or(width.len())].parse().ok()?;
    Some(if width.contains('%') {
        number * 6.0
    } else {
        number
    })
}

/// The file extension, or `base64` for an image within the address.
fn image_format(address: &str) -> String {
    if address.starts_with("data:") {
        return "base64".to_owned();
    }
    let path = address.split(['?', '#']).next().unwrap_or_default();
    let extension = path.rsplit_once('.').map(|(_, extension)| extension);
    extension.unwrap_or_default().to_lowercase()
}
