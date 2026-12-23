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

/// canonicalize() on Windows gives a verbatim path (\\?\C:\...); the usual form for a drive path.
pub fn plain_windows_path(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

/// `p` with `suffix` appended to its file name (`viber.db` -> `viber.db-wal`).
pub fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// The extension of a file name with its dot: only letters and digits (at most 10), so that a name the
/// sender chose cannot add directories to a copy; "" otherwise. Both / and \\ separate directories, and
/// leading dots of the name (hidden files) do not count.
pub fn extension(p: &str) -> &str {
    let base = p.rsplit(['/', '\\']).next().unwrap_or(p);
    let stripped = base.trim_start_matches('.');
    let ext = match stripped.rfind('.') {
        Some(i) => &stripped[i..],
        None => return "",
    };
    let body = &ext[1..];
    if !body.is_empty() && body.len() <= 10 && body.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "" }
}

pub fn show(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbatim_windows_paths() {
        assert_eq!(
            plain_windows_path(Path::new(r"\\?\C:\Users\u\viberdb.exe")),
            PathBuf::from(r"C:\Users\u\viberdb.exe")
        );
        assert_eq!(plain_windows_path(Path::new(r"\\?\UNC\host\share\x")), PathBuf::from(r"\\?\UNC\host\share\x"));
        assert_eq!(plain_windows_path(Path::new("/usr/bin/x")), PathBuf::from("/usr/bin/x"));
    }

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
