//! Serves email previews to the window and opens the links clicked in them.
//!
//! `preview://localhost/<message>/` is the document, and
//! `preview://localhost/<message>/part/<index>` is a file embedded in it.

use std::process::Command;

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
    let is_preview_frame = url.scheme() == PREVIEW_SCHEME && url.query() == Some(FRAME_QUERY);
    is_dev_server || is_preview_frame || ["tauri", "about"].contains(&url.scheme())
}

/// Other schemes could start another app with content from an email.
fn is_web_or_mail_link(url: &Url) -> bool {
    ["http", "https", "mailto"].contains(&url.scheme())
}

/// Does nothing for a link that is not a web or mail link.
fn open_in_browser(url: &Url) {
    if !is_web_or_mail_link(url) {
        return;
    }
    let url = url.to_string();
    spawn_blocking(move || {
        if let Err(error) = Command::new("/usr/bin/open").arg(url).status() {
            eprintln!("could not open a link: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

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
            "preview://localhost/1/",
        ] {
            assert!(!leaves(link), "{link}");
        }
    }

    #[test]
    fn a_link_in_an_email_does_not_replace_the_preview() {
        let frame = Url::parse("preview://localhost/7/?frame").unwrap();
        assert!(is_app_page(&frame));
        assert!(is_app_page(&frame.join("#terms").unwrap()));
        for link in ["/orders/1", "/3/", "orders", "?page=2"] {
            assert!(!is_app_page(&frame.join(link).unwrap()), "{link}");
        }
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
