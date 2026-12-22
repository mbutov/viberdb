//! The files the binary carries: unsee for its platform (release builds) and the documentation.
//! Without installation they are written on demand into the private cache; `install` writes them into
//! the data directory, `uninstall` removes it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::error::{IoContext, Result};
use crate::keys::hex;
use crate::paths::{self, home};
use crate::platform;

/// Unsee built from the same source in the same release build; empty in builds from the sources.
pub const UNSEE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundled_unsee"));
/// The short documentation for agents.
pub const LLMS: &str = include_str!("../llms.txt");
/// The English pages of the documentation site in one file.
pub const LLMS_FULL: &str = include_str!(concat!(env!("OUT_DIR"), "/llms-full.txt"));

fn unsee_name() -> String {
    format!("viberdb-unsee{}", platform::EXE)
}

/// Where `install` puts the files: $XDG_DATA_HOME/viberdb or ~/.local/share/viberdb, on Windows the
/// installation directory %LOCALAPPDATA%\Programs\viberdb.
pub fn data_dir() -> PathBuf {
    if cfg!(windows) {
        return platform::cache_base().join("Programs").join("viberdb");
    }
    match env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        Some(d) => PathBuf::from(d).join("viberdb"),
        None => home().join(".local").join("share").join("viberdb"),
    }
}

/// The installed unsee (used only when its source mark names the source of this program).
pub fn installed_unsee() -> PathBuf {
    data_dir().join("unsee").join(unsee_name())
}

pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// Writes `data` as an executable file through a temporary file next to it, so that a running viberdb
/// never sees half of it.
fn write_executable(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let part = tempfile::Builder::new().prefix(".viberdb-unsee-").tempfile_in(dir).at(dir)?;
    fs::write(part.path(), data).at(part.path())?;
    paths::chmod(part.path(), 0o755).at(part.path())?;
    part.into_temp_path().persist(path).map_err(|e| e.error).at(path)?;
    Ok(())
}

/// The source mark of an unsee build file: the sha256 of the unsee source it was built from.
fn mark(exe: &Path) -> PathBuf {
    exe.with_extension("source-sha256")
}

/// Writes an unsee build with its source mark.
fn write_unsee(exe: &Path, data: &[u8], source_sha: &str) -> Result<()> {
    write_executable(exe, data)?;
    let m = mark(exe);
    fs::write(&m, source_sha).at(&m)
}

/// The bundled unsee written once into `<cache>/bin/bundled/<sha>/` with the mark of `source_sha` (the
/// source this binary carries: the release build made both from it); None without a bundled unsee.
pub fn extract_unsee(cache: &Path, source_sha: &str) -> Result<Option<PathBuf>> {
    if UNSEE.is_empty() {
        return Ok(None);
    }
    let sha = sha256(UNSEE);
    let exe = cache.join("bin").join("bundled").join(&sha[..16]).join(unsee_name());
    let current = fs::read(&exe).is_ok_and(|d| sha256(&d) == sha)
        && fs::read_to_string(mark(&exe)).is_ok_and(|m| m.trim() == source_sha);
    if !current {
        write_unsee(&exe, UNSEE, source_sha)?;
    }
    Ok(Some(exe))
}

/// Writes the bundled files into `dir` (the data directory): unsee (if bundled) with the mark of
/// `source_sha`, the documentation, VERSION. Returns what was written.
pub fn write_data(dir: &Path, source_sha: &str) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    if !UNSEE.is_empty() {
        let exe = dir.join("unsee").join(unsee_name());
        write_unsee(&exe, UNSEE, source_sha)?;
        written.push(exe);
    }
    let docs = dir.join("docs");
    fs::create_dir_all(&docs).at(&docs)?;
    for (name, text) in [("llms.txt", LLMS), ("llms-full.txt", LLMS_FULL)] {
        let p = docs.join(name);
        fs::write(&p, text).at(&p)?;
        written.push(p);
    }
    let v = dir.join("VERSION");
    fs::write(&v, format!("{}\n", env!("CARGO_PKG_VERSION"))).at(&v)?;
    written.push(v);
    Ok(written)
}

/// Removes what `write_data` wrote; on Windows the data directory is also the installation directory,
/// so only the bundled files go there, not the command.
pub fn remove_data(dir: &Path) -> Result<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }
    // "helper": the name of the unsee directory before 0.6.1
    for sub in ["unsee", "helper", "docs"] {
        let p = dir.join(sub);
        if p.exists() {
            fs::remove_dir_all(&p).at(&p)?;
        }
    }
    let _ = fs::remove_file(dir.join("VERSION"));
    // the directory itself when nothing else is left in it
    let _ = fs::remove_dir(dir);
    Ok(Some(dir.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documentation_is_inside() {
        assert!(LLMS.starts_with("# viberdb"));
        assert!(LLMS_FULL.contains("# History of versions") && LLMS_FULL.contains("# Keys of viber.db"));
    }

    #[test]
    fn a_bundled_helper_is_inside_when_the_build_got_one() {
        // the release workflow builds unsee first and passes it in VIBERDB_BUNDLE_UNSEE
        if option_env!("VIBERDB_BUNDLE_UNSEE").is_some_and(|p| !p.is_empty()) {
            assert!(!UNSEE.is_empty(), "VIBERDB_BUNDLE_UNSEE was set but nothing is bundled");
        }
    }

    #[test]
    fn data_written_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("viberdb");
        let written = write_data(&dir, "src").unwrap();
        assert!(written.contains(&dir.join("docs").join("llms.txt")));
        assert_eq!(fs::read_to_string(dir.join("VERSION")).unwrap().trim(), env!("CARGO_PKG_VERSION"));
        assert_eq!(remove_data(&dir).unwrap(), Some(dir.clone()));
        assert!(!dir.exists());
    }

    #[test]
    fn a_helper_is_written_once_and_executable() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("bin").join("viberdb-unsee");
        write_executable(&exe, b"unsee").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"unsee");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755);
        }
        write_unsee(&exe, b"unsee", "src").unwrap();
        assert_eq!(fs::read_to_string(d.path().join("bin").join("viberdb-unsee.source-sha256")).unwrap(), "src");
    }
}
