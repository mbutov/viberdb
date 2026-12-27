//! The secret of the server the backup service runs (spec 022 User Story 8, FR-017): kept in a file next to
//! config.toml that only the owner reads, so the link (a bookmark) works across restarts of the service and of
//! the computer; `viberdb web --new-secret` replaces it, ending the sessions of the old one.

use std::fs;
use std::path::PathBuf;

use super::guard;
use crate::base::config;
use crate::base::error::{IoContext, Result};
use crate::base::paths;

/// The port of the service's server unless `[backup] web_port` says otherwise.
pub const DEFAULT_PORT: u16 = 8423;

fn path() -> PathBuf {
    config::path().with_file_name("web-secret")
}

/// The port of the service's server.
pub fn port(cfg: &config::Config) -> u16 {
    cfg.backup_web_port.unwrap_or(DEFAULT_PORT)
}

/// The kept secret, when there is one.
pub fn read() -> Option<String> {
    let s = fs::read_to_string(path()).ok()?.trim().to_string();
    (s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())).then_some(s)
}

/// The kept secret, made and written on first use.
pub fn load_or_make() -> Result<String> {
    match read() {
        Some(s) => Ok(s),
        None => renew(),
    }
}

/// A new secret, written in place of the old one.
pub fn renew() -> Result<String> {
    let secret = guard::new_secret()?;
    let path = path();
    if let Some(dir) = path.parent() {
        paths::create_private_dir(dir).at(dir)?;
    }
    let tmp = path.with_extension("part");
    fs::write(&tmp, format!("{secret}\n")).at(&tmp)?;
    paths::chmod(&tmp, 0o600).at(&tmp)?;
    fs::rename(&tmp, &path).at(&path)?;
    Ok(secret)
}

/// The link of the service's server.
pub fn link(port: u16, secret: &str) -> String {
    format!("http://127.0.0.1:{port}/?key={secret}")
}
