//! Finds the app that listens on a port, to name it in an error.

use std::process::Command;

use tokio::task::spawn_blocking;

/// Returns `None` when `lsof` cannot tell, such as when another user owns the
/// process.
pub async fn find(port: u16) -> Option<String> {
    spawn_blocking(move || ask_lsof(port)).await.ok().flatten()
}

fn ask_lsof(port: u16) -> Option<String> {
    // The full path, because an app opened from Finder has a short PATH.
    let output = Command::new("/usr/sbin/lsof")
        .args(["-nP", "-sTCP:LISTEN", "+c", "0", "-Fc"])
        .arg(format!("-iTCP:{port}"))
        .output()
        .ok()?;
    let fields = String::from_utf8_lossy(&output.stdout);
    let name = fields.lines().find_map(|field| field.strip_prefix('c'))?;
    Some(name.replace("\\x20", " "))
}
