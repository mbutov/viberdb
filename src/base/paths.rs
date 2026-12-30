//! Small path helpers: ~ expansion, lexical absolute paths, the cache directory.

use std::env;
use std::path::{Component, Path, PathBuf};

use crate::base::platform::home;

/// ~/.cache/viberdb, ~/Library/Caches/viberdb on macOS, %LOCALAPPDATA%\viberdb (or $XDG_CACHE_HOME/viberdb).
pub fn cache_dir() -> PathBuf {
    match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x).join("viberdb"),
        None => crate::base::platform::cache_base().join("viberdb"),
    }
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

/// The path with its existing part resolved (symlinks, the case of names), so that a directory reached through
/// a link is known.
pub fn resolve(p: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(r) = std::fs::canonicalize(&cur) {
            return missing.into_iter().rev().fold(r, |acc: PathBuf, part| acc.join(part));
        }
        match (cur.file_name().map(ToOwned::to_owned), cur.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name);
                cur = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// Refuses to write `target` when `dir`, the directory it is written into, is inside a Viber profile: the one
/// the command reads (`profile`), and always the one the Viber of this user lives in, also when the command reads
/// another profile, a backup copy or a plain database.
pub fn keep_out(target: &Path, dir: &Path, profile: Option<&Path>) -> crate::base::error::Result<()> {
    let real = resolve(dir);
    let own = crate::base::platform::default_profile();
    for p in profile.into_iter().chain([own.as_path()]) {
        if !p.as_os_str().is_empty() && real.starts_with(resolve(p)) {
            return crate::base::error::fail(format!(
                "{} is inside the Viber profile {}: viberdb never writes there; choose another place",
                target.display(),
                p.display()
            ));
        }
    }
    Ok(())
}

/// Makes the names in a directory durable (a file renamed into it stays after a power cut); where that cannot
/// be asked for, nothing.
pub fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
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
