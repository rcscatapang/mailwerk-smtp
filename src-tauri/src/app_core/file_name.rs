//! Names for saved files. A name from an email is untrusted, so none of these
//! can point outside the folder that the user chooses.

/// macOS and Windows allow 255. This leaves room for a number and an extension.
const MAX_BYTES: usize = 200;

/// The name the email gives an attachment, or one made from its type.
pub fn for_attachment(name: Option<&str>, content_type: &str) -> String {
    let last_part = name.and_then(|name| name.rsplit(['/', '\\']).next());
    match clean(last_part.unwrap_or_default()) {
        name if name.is_empty() => format!("attachment{}", extension(content_type)),
        name => name,
    }
}

pub fn for_message(subject: Option<&str>) -> String {
    match clean(&subject.unwrap_or_default().replace(['/', '\\'], "-")) {
        name if name.is_empty() => "message.eml".to_owned(),
        name => format!("{name}.eml"),
    }
}

/// Adds a number to a name that is already in `taken`, ignoring case, because
/// macOS and Windows do.
pub fn unique(name: String, taken: &[String]) -> String {
    let is_taken = |name: &str| {
        let name = name.to_lowercase();
        taken.iter().any(|other| other.to_lowercase() == name)
    };
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name.as_str(), ""),
    };
    let numbered = (2..).map(|number| format!("{stem} ({number}){extension}"));
    std::iter::once(name.clone())
        .chain(numbered)
        .find(|name| !is_taken(name))
        .unwrap_or(name)
}

/// Leading dots would hide the file. Finder shows a ":" as a "/".
fn clean(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .map(|c| if c == ':' { '-' } else { c })
        .collect();
    let name = name.trim().trim_start_matches('.').trim();
    let name = shorten(name).to_owned();
    #[cfg(windows)]
    let name = for_windows(&name);
    name
}

/// Windows refuses some characters, a dot or space at the end, and the names of
/// old devices with any extension.
#[cfg(any(windows, test))]
fn for_windows(name: &str) -> String {
    const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];
    /// These have one digit, such as COM1.
    const NUMBERED_DEVICES: [&str; 2] = ["COM", "LPT"];

    let name = name.replace(['<', '>', '"', '|', '?', '*'], "-");
    let name = name.trim_end_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let is_in = |devices: &[&str], stem: &str| devices.iter().any(|d| d.eq_ignore_ascii_case(stem));
    let without_digit = stem.strip_suffix(char::is_numeric);
    let is_device =
        is_in(&DEVICES, stem) || without_digit.is_some_and(|stem| is_in(&NUMBERED_DEVICES, stem));
    if is_device {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

/// Keeps the end of a long name, which has the extension.
fn shorten(name: &str) -> &str {
    let mut start = name.len().saturating_sub(MAX_BYTES);
    while !name.is_char_boundary(start) {
        start += 1;
    }
    &name[start..]
}

fn extension(content_type: &str) -> &'static str {
    match content_type {
        "application/pdf" => ".pdf",
        "application/zip" => ".zip",
        "image/gif" => ".gif",
        "image/jpeg" => ".jpg",
        "image/png" => ".png",
        "message/rfc822" => ".eml",
        "text/calendar" => ".ics",
        "text/csv" => ".csv",
        "text/html" => ".html",
        "text/plain" => ".txt",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_windows_have_nothing_that_it_refuses() {
        for (name, expected) in [
            ("Are you sure?.eml", "Are you sure-.eml"),
            ("a<b>c|d\"e*.txt", "a-b-c-d-e-.txt"),
            ("report. .", "report"),
            ("CON", "_CON"),
            ("nul.txt", "_nul.txt"),
            ("Com1.tar.gz", "_Com1.tar.gz"),
            ("LPT9 .txt", "_LPT9 .txt"),
            ("COM.txt", "COM.txt"),
            ("COM10.txt", "COM10.txt"),
            ("CON1.txt", "CON1.txt"),
            ("console.txt", "console.txt"),
        ] {
            assert_eq!(for_windows(name), expected, "{name}");
        }
    }
}
