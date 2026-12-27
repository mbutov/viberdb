//! Opening a link in the default browser (spec 022 research R12): started detached, never waited for.

use std::process::{Command, Stdio};

/// Starts the browser of the system on `link`.
pub fn open(link: &str) -> std::io::Result<()> {
    let mut c = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        // the protocol handler of the system: explorer.exe drops a URL with a query (`?key=...`, checked on
        // Windows 11), and `start` would need cmd, its window and its quoting
        let mut c = Command::new("rundll32.exe");
        c.arg("url.dll,FileProtocolHandler");
        c
    } else {
        Command::new("xdg-open")
    };
    // the secret a restarted server got (web::SECRET_VAR) is not the browser's business
    c.arg(link).env_remove("VIBERDB_WEB_SECRET").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut child = c.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
