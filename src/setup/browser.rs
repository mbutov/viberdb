//! Opening a link in the default browser (spec 022 research R12): started detached, never waited for.

use std::process::{Command, Stdio};

/// Starts the browser of the system on `link`.
pub fn open(link: &str) -> std::io::Result<()> {
    let mut c = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // explorer takes a URL and hands it to the default browser; `start` would need cmd and its quoting
        Command::new("explorer")
    } else {
        Command::new("xdg-open")
    };
    c.arg(link).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = c.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
