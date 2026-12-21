//! Small path helpers: ~ expansion, lexical absolute paths, the cache directory.

use std::env;
use std::path::{Component, Path, PathBuf};

pub fn home() -> PathBuf {
    env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// `~` and `~/x` to the home directory.
pub fn expand_user(p: &str) -> PathBuf {
    if p == "~" {
        home()
    } else if let Some(rest) = p.strip_prefix("~/") {
        home().join(rest)
    } else {
        PathBuf::from(p)
    }
}

/// Absolute and normalized (`.` and `..` resolved) without touching the file system.
pub fn abspath(p: impl AsRef<Path>) -> PathBuf {
    let p = p.as_ref();
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        env::current_dir().unwrap_or_else(|_| PathBuf::from("/")).join(p)
    };
    let mut out = PathBuf::new();
    for c in joined.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// ~/.cache/viberdb, ~/Library/Caches/viberdb on macOS (or $XDG_CACHE_HOME/viberdb).
pub fn cache() -> PathBuf {
    match env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x).join("viberdb"),
        None => crate::platform::cache_base().join("viberdb"),
    }
}

pub fn show(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn abspath_normalizes() {
        assert_eq!(abspath("/a/./b/../c"), PathBuf::from("/a/c"));
        assert_eq!(abspath("/../x"), PathBuf::from("/x"));
    }
}
