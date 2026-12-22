//! The files the binary carries: the helper for its platform (release builds) and the documentation.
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

/// The helper of the release this binary belongs to; empty in builds from the sources.
pub const HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/bundled_helper"));
/// The short documentation for agents.
pub const LLMS: &str = include_str!("../llms.txt");
/// The English pages of the documentation site in one file.
pub const LLMS_FULL: &str = include_str!(concat!(env!("OUT_DIR"), "/llms-full.txt"));

fn helper_name() -> String {
    format!("viber_see{}", platform::EXE)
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

/// The installed helper (it is used only when its sha256 is the expected one).
pub fn installed_helper() -> PathBuf {
    data_dir().join("helper").join(helper_name())
}

pub fn sha256(data: &[u8]) -> String {
    hex(&Sha256::digest(data))
}

/// The bundled helper when there is one and its sha256 is `expected`.
pub fn helper_if(expected: &str) -> Option<&'static [u8]> {
    (!HELPER.is_empty() && sha256(HELPER) == expected).then_some(HELPER)
}

/// Writes `data` as an executable file through a temporary file next to it, so that a running viberdb
/// never sees half of it.
fn write_executable(path: &Path, data: &[u8]) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let part = tempfile::Builder::new().prefix(".viber_see-").tempfile_in(dir).at(dir)?;
    fs::write(part.path(), data).at(part.path())?;
    paths::chmod(part.path(), 0o755).at(part.path())?;
    part.into_temp_path().persist(path).map_err(|e| e.error).at(path)?;
    Ok(())
}

/// The bundled helper written into `<cache>/bin/bundled/<sha>/`, once; None without a matching one.
pub fn extract_helper(cache: &Path, expected: &str) -> Result<Option<PathBuf>> {
    let Some(data) = helper_if(expected) else { return Ok(None) };
    let exe = cache.join("bin").join("bundled").join(&expected[..16.min(expected.len())]).join(helper_name());
    let current = fs::read(&exe).map(|d| sha256(&d) == expected).unwrap_or(false);
    if !current {
        write_executable(&exe, data)?;
    }
    Ok(Some(exe))
}

/// Writes the bundled files into `dir` (the data directory): the helper (if bundled), the documentation,
/// VERSION. Returns what was written.
pub fn write_data(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    if !HELPER.is_empty() {
        let exe = dir.join("helper").join(helper_name());
        write_executable(&exe, HELPER)?;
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
    for sub in ["helper", "docs"] {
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
    fn a_bundled_helper_is_the_released_one_for_this_platform() {
        // only in builds that bundle one (the release workflow); then it must fit prebuilt.json
        if option_env!("VIBERDB_BUNDLE_HELPER").is_some_and(|p| !p.is_empty()) {
            assert!(!HELPER.is_empty(), "VIBERDB_BUNDLE_HELPER was set but nothing is bundled");
            assert!(crate::decrypt::bundled_helper_fits(), "the bundled helper is not the one of prebuilt.json");
        }
    }

    #[test]
    fn data_written_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("viberdb");
        let written = write_data(&dir).unwrap();
        assert!(written.contains(&dir.join("docs").join("llms.txt")));
        assert_eq!(fs::read_to_string(dir.join("VERSION")).unwrap().trim(), env!("CARGO_PKG_VERSION"));
        assert_eq!(remove_data(&dir).unwrap(), Some(dir.clone()));
        assert!(!dir.exists());
    }

    #[test]
    fn a_helper_is_written_once_and_executable() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("bin").join("viber_see");
        write_executable(&exe, b"helper").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"helper");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&exe).unwrap().permissions().mode() & 0o777, 0o755);
        }
        // only a bundled helper with the expected sha256 counts
        assert_eq!(extract_helper(d.path(), "0000").unwrap(), None);
    }
}
