//! Events of WebView2, the web view of Windows, that Tauri does not pass on.
//!
//! WebView2 reports a link in the preview frame to the frame's own events, and
//! keeps the keys pressed in a page from the menu.

use ::windows::{
    core::{Interface, Result, BOOL, PWSTR},
    Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_MENU, VK_SHIFT,
    },
};
use tauri::{async_runtime::spawn_blocking, AppHandle, Manager, Url};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2AcceleratorKeyPressedEventArgs, ICoreWebView2AcceleratorKeyPressedEventArgs2,
        ICoreWebView2Controller, ICoreWebView2NavigationStartingEventArgs,
        ICoreWebView2NewWindowRequestedEventArgs, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    },
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
};

use crate::{
    menu::{self, Keys},
    preview, windows,
};

const DELETE: Keys = Keys {
    ctrl: false,
    alt: false,
    shift: false,
    key: VK_DELETE.0 as u32,
};

pub fn handle_events(app: &AppHandle) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(windows::MAIN) else {
        return Ok(());
    };
    let app = app.clone();
    window.with_webview(move |webview| {
        if let Err(error) = add_handlers(app, &webview.controller()) {
            eprintln!("could not handle the events of WebView2: {error}");
        }
    })
}

fn add_handlers(app: AppHandle, controller: &ICoreWebView2Controller) -> Result<()> {
    let on_key = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
        args.map_or(Ok(()), |args| handle_key(&app, &args))
    }));
    let on_frame_navigation = NavigationStartingEventHandler::create(Box::new(|_, args| {
        args.map_or(Ok(()), |args| handle_frame_navigation(&args))
    }));
    let on_new_window = NewWindowRequestedEventHandler::create(Box::new(|_, args| {
        args.map_or(Ok(()), |args| handle_new_window(&args))
    }));

    // The handlers stay for as long as the window, so nothing removes them.
    let mut token = 0;
    // SAFETY: Tauri runs this on the thread that owns the web view.
    unsafe {
        let webview = controller.CoreWebView2()?;
        controller.add_AcceleratorKeyPressed(&on_key, &mut token)?;
        webview.add_FrameNavigationStarting(&on_frame_navigation, &mut token)?;
        webview.add_NewWindowRequested(&on_new_window, &mut token)
    }
}

/// Runs the menu item with these keys, and keeps the browser's own shortcuts,
/// such as F5 and Ctrl+P, from the page.
fn handle_key(app: &AppHandle, args: &ICoreWebView2AcceleratorKeyPressedEventArgs) -> Result<()> {
    let mut kind = Default::default();
    let mut status = Default::default();
    let mut key = 0;
    // SAFETY: WebView2 calls this with valid arguments.
    unsafe {
        args.KeyEventKind(&mut kind)?;
        args.PhysicalKeyStatus(&mut status)?;
        args.VirtualKey(&mut key)?;
        // Older versions of WebView2 lack this.
        if let Ok(args) = args.cast::<ICoreWebView2AcceleratorKeyPressedEventArgs2>() {
            args.SetIsBrowserAcceleratorKeyEnabled(tauri::is_dev())?;
        }
    }
    let is_down = [
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
        COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    ]
    .contains(&kind);
    let pressed = Keys {
        ctrl: is_held(VK_CONTROL),
        alt: is_held(VK_MENU),
        shift: is_held(VK_SHIFT),
        key,
    };
    // The window deletes only while the email has the focus. WebView2 still gets
    // the key, for a text field. A held key must not empty the mailbox.
    if pressed == DELETE && is_down && !status.WasKeyDown.as_bool() {
        let app = app.clone();
        spawn_blocking(move || menu::send(&app, "delete-message"));
        return Ok(());
    }
    let Some(id) = menu::item_with_keys(pressed).filter(|_| is_down) else {
        return Ok(());
    };
    // SAFETY: as above.
    unsafe { args.SetHandled(true)? };
    // After this event, because the item can call WebView2 again.
    let app = app.clone();
    spawn_blocking(move || menu::run(&app, id));
    Ok(())
}

/// The highest bit says that the key is down, which makes the number negative.
fn is_held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: this only reads the state of the keyboard.
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// Only the preview stays in the frame. Anything else is a link in an email, or
/// something that the email tries to load without a click.
fn handle_frame_navigation(args: &ICoreWebView2NavigationStartingEventArgs) -> Result<()> {
    let mut address = PWSTR::null();
    let mut is_click = BOOL::default();
    // SAFETY: WebView2 calls this with valid arguments.
    unsafe {
        args.Uri(&mut address)?;
        args.IsUserInitiated(&mut is_click)?;
    }
    let url = Url::parse(&take_pwstr(address)).ok();
    if url.as_ref().is_some_and(preview::is_preview_frame) {
        return Ok(());
    }
    // SAFETY: as above.
    unsafe { args.SetCancel(true)? };
    open_clicked(url, is_click);
    Ok(())
}

/// A link with a `target`. Tauri opens no window for it.
fn handle_new_window(args: &ICoreWebView2NewWindowRequestedEventArgs) -> Result<()> {
    let mut address = PWSTR::null();
    let mut is_click = BOOL::default();
    // SAFETY: WebView2 calls this with valid arguments.
    unsafe {
        args.SetHandled(true)?;
        args.Uri(&mut address)?;
        args.IsUserInitiated(&mut is_click)?;
    }
    open_clicked(Url::parse(&take_pwstr(address)).ok(), is_click);
    Ok(())
}

/// An email must not open the browser by itself, because that would tell the
/// sender that it was opened.
fn open_clicked(url: Option<Url>, is_click: BOOL) {
    if let Some(url) = url.filter(|_| is_click.as_bool()) {
        preview::open_in_browser(&url);
    }
}
