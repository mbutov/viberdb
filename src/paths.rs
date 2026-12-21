//! Small path helpers: ~ expansion, lexical absolute paths, the cache directory.

use std::env;
use std::path::{Component, Path, PathBuf};

pub fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

/// Unix permissions of a file or directory; on Windows the files of the user are private by default.
pub fn chmod(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

/// A directory only its owner may enter (created with that mode, not chmod-ed afterwards).
pub fn create_private_dir(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(path)?;
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(path)?;
    chmod(path, 0o700)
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
    #[cfg(unix)]
    fn abspath_normalizes() {
        assert_eq!(abspath("/a/./b/../c"), PathBuf::from("/a/c"));
        assert_eq!(abspath("/../x"), PathBuf::from("/x"));
    }

    #[test]
    #[cfg(windows)]
    fn abspath_normalizes() {
        assert_eq!(abspath(r"C:\a\.\b\..\c"), PathBuf::from(r"C:\a\c"));
        assert_eq!(abspath(r"C:\..\x"), PathBuf::from(r"C:\x"));
    }
}
