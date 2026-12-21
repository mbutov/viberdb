//! Where the Viber libraries come from: an installed Viber or the one unpacked by `get-viber`.
//!
//! Layout of a downloaded one: <cache>/viber/<version>/{viber.deb, lib/, plugins/sqldrivers/}
//! and <cache>/viber/current -> <version>, the same lib/ and plugins/ layout as /opt/viber.

use std::fs;
use std::path::{Path, PathBuf};

use crate::paths;

pub const INSTALLED: &str = "/opt/viber";
pub const DRIVER: &str = "plugins/sqldrivers/libqsqlite.so";

pub fn viber_cache() -> PathBuf {
    paths::cache().join("viber")
}

pub fn current() -> PathBuf {
    viber_cache().join("current")
}

pub fn has_driver(viber_dir: &Path) -> bool {
    viber_dir.join(DRIVER).is_file()
}

/// Installed Viber, else the downloaded one; the real path, so the helper is built per version.
pub fn default_dir() -> PathBuf {
    let installed = PathBuf::from(INSTALLED);
    if has_driver(&installed) || !has_driver(&current()) {
        return installed;
    }
    fs::canonicalize(current()).unwrap_or_else(|_| current())
}

/// Version recorded by `get-viber` in <dir>/viber.json, None for an installed Viber.
pub fn downloaded_version(viber_dir: &Path) -> Option<serde_json::Value> {
    let text = fs::read_to_string(viber_dir.join("viber.json")).ok()?;
    let meta: serde_json::Value = serde_json::from_str(&text).ok()?;
    meta.get("version").cloned()
}
