//! Serves email previews to the window and opens the links clicked in them.
//!
//! `preview://localhost/<message>/` is the document, and
//! `preview://localhost/<message>/part/<index>` is a file embedded in it. On
//! Windows, both start with `http://preview.localhost/`.

use tauri::{
    async_runtime::spawn_blocking,
    http::{header, Response, StatusCode},
    plugin::{Builder, TauriPlugin},
    AppHandle, Manager, Url, Wry,
};

use crate::app_core::{Core, Resource, PREVIEW_SCHEME};

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::new("preview")
        .register_asynchronous_uri_scheme_protocol(PREVIEW_SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            let path = request.uri().path().to_owned();
            spawn_blocking(move || responder.respond(respond(&app, &path)));
        })
        .on_navigation(|_, url| {
            let stays_in_app = is_app_page(url);
            if !stays_in_app {
                open_in_browser(url);
            }
            stays_in_app
        })
        .build()
}

fn respond(app: &AppHandle, path: &str) -> Response<Vec<u8>> {
    let core = app.state::<Core>();
    let resource = match parse_path(path) {
        Some((id, None)) => core.preview_document(id),
        Some((id, Some(index))) => core.preview_part(id, index),
        None => Ok(None),
    };
    match resource {
        Ok(Some(resource)) => serve(resource),
        Ok(None) => status_only(StatusCode::NOT_FOUND),
        Err(error) => {
            eprintln!("could not serve a preview: {error}");
            status_only(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

fn parse_path(path: &str) -> Option<(i64, Option<usize>)> {
    let (id, rest) = path.strip_prefix('/')?.split_once('/')?;
    let part = match rest {
        "" => None,
        rest => Some(rest.strip_prefix("part/")?.parse().ok()?),
    };
    Some((id.parse().ok()?, part))
}

fn serve(resource: Resource) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, resource.content_type)
        .header(header::CONTENT_SECURITY_POLICY, resource.policy)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(header::CACHE_CONTROL, "no-store")
        // Chromium looks up the hosts of links on a web page before a click,
        // which can tell the sender that the email was opened.
        .header(header::X_DNS_PREFETCH_CONTROL, "off")
        .body(resource.body)
        .unwrap_or_else(|_| status_only(StatusCode::INTERNAL_SERVER_ERROR))
}

fn status_only(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

/// Marks the address that `message-views.tsx` gives the preview frame. A
/// relative link in an email also gets the preview scheme, but not this query.
const FRAME_QUERY: &str = "frame";

/// The app's own pages and the preview frame. Anything else is a link in an
/// email.
fn is_app_page(url: &Url) -> bool {
    let is_dev_server =
        tauri::is_dev() && url.host_str() == Some("localhost") && url.port() == Some(1430);
    let is_ui = is_served_as("tauri", url) || url.scheme() == "about";
    is_dev_server || is_ui || is_preview_frame(url)
}

pub fn is_preview_frame(url: &Url) -> bool {
    is_served_as(PREVIEW_SCHEME, url) && url.query() == Some(FRAME_QUERY)
}

/// On Windows, Tauri serves a custom scheme from `http://<scheme>.localhost` in
/// place of `<scheme>://localhost`.
fn is_served_as(scheme: &str, url: &Url) -> bool {
    if cfg!(windows) {
        url.scheme() == "http" && url.host_str() == Some(&format!("{scheme}.localhost"))
    } else {
        url.scheme() == scheme
    }
}

/// Other schemes could start another app with content from an email.
fn is_web_or_mail_link(url: &Url) -> bool {
    // On Windows, a relative link in an email is a web address of the preview.
    ["http", "https", "mailto"].contains(&url.scheme()) && !is_served_as(PREVIEW_SCHEME, url)
}

/// Does nothing for a link that is not a web or mail link.
pub fn open_in_browser(url: &Url) {
    if !is_web_or_mail_link(url) {
        return;
    }
    let url = url.clone();
    spawn_blocking(move || open(&url));
}

#[cfg(not(windows))]
fn open(url: &Url) {
    let opened = std::process::Command::new("/usr/bin/open")
        .arg(url.as_str())
        .status();
    if let Err(error) = opened {
        eprintln!("could not open a link: {error}");
    }
}

#[cfg(windows)]
fn open(url: &Url) {
    use ::windows::{
        core::{w, HSTRING},
        Win32::{
            System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE},
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        },
    };

    /// `ShellExecuteW` returns an error code up to this number.
    const LAST_ERROR: isize = 32;

    let link = HSTRING::from(escape_for_command_line(url));
    // SAFETY: the strings live until the call returns. `ShellExecuteW` can need
    // COM, and a second start of COM on this thread changes nothing.
    let result = unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        ShellExecuteW(None, w!("open"), &link, None, None, SW_SHOWNORMAL)
    };
    if result.0 as isize <= LAST_ERROR {
        eprintln!("could not open a link: error {}", result.0 as isize);
    }
}

/// Windows puts the link in the command line of the app that opens it. A quote
/// in a `mailto` link would end the link there and add options from the email.
#[cfg(any(windows, test))]
fn escape_for_command_line(url: &Url) -> String {
    url.as_str().replace('"', "%22").replace(' ', "%20")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The address of a page that the app serves on this system.
    fn preview(path: &str) -> String {
        match cfg!(windows) {
            true => format!("http://preview.localhost{path}"),
            false => format!("preview://localhost{path}"),
        }
    }

    #[test]
    fn only_web_and_mail_links_leave_the_app() {
        let leaves = |link: &str| {
            let url = Url::parse(link).unwrap();
            !is_app_page(&url) && is_web_or_mail_link(&url)
        };
        for link in ["http://a.test/", "https://a.test/", "mailto:a@example.test"] {
            assert!(leaves(link), "{link}");
        }
        for link in [
            "file:///etc/hosts",
            "ssh://a.test",
            "javascript:1",
            &preview("/1/"),
        ] {
            assert!(!leaves(link), "{link}");
        }
    }

    #[test]
    fn a_link_in_an_email_does_not_replace_the_preview() {
        let frame = Url::parse(&preview("/7/?frame")).unwrap();
        assert!(is_app_page(&frame));
        assert!(is_app_page(&frame.join("#terms").unwrap()));
        for link in ["/orders/1", "/3/", "orders", "?page=2"] {
            assert!(!is_app_page(&frame.join(link).unwrap()), "{link}");
        }
    }

    #[test]
    fn a_mail_link_cannot_add_options_to_a_command_line() {
        let url = Url::parse("mailto:a\" /attach \"C:\\a@example.test").unwrap();
        let link = escape_for_command_line(&url);
        assert!(!link.contains(['"', ' ']), "{link}");
    }

    #[test]
    fn a_preview_does_not_look_up_the_hosts_of_its_links() {
        let response = serve(Resource {
            content_type: "text/html".to_owned(),
            policy: String::new(),
            body: Vec::new(),
        });
        assert_eq!(response.headers()["x-dns-prefetch-control"], "off");
    }

    #[test]
    fn reads_only_message_and_part_paths() {
        assert_eq!(parse_path("/7/"), Some((7, None)));
        assert_eq!(parse_path("/7/part/2"), Some((7, Some(2))));
        for path in ["/", "/7", "/x/", "/7/part/", "/7/part/x", "/7/other"] {
            assert_eq!(parse_path(path), None, "{path}");
        }
    }
}
