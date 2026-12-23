//! The files the binary carries: the documentation. `install` writes it into the data directory,
//! `uninstall` removes it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::base::error::{IoContext, Result};
use crate::base::platform;
use crate::base::platform::home;

/// The short documentation for agents.
pub const LLMS: &str = include_str!("../../llms.txt");
/// The English pages of the documentation site in one file.
pub const LLMS_FULL: &str = include_str!(concat!(env!("OUT_DIR"), "/llms-full.txt"));
/// The pages of the database: the tables, the codes, the query samples, the Viber versions and transitions
/// (`docs schema`).
pub const SCHEMA: &str = include_str!(concat!(env!("OUT_DIR"), "/schema.txt"));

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

/// Writes the bundled files into `dir` (the data directory): the documentation and VERSION; removes
/// the viberdb-unsee of earlier versions. Returns what was written.
pub fn write_data(dir: &Path) -> Result<Vec<PathBuf>> {
    remove_helper(dir)?;
    let mut written = Vec::new();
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

/// The viberdb-unsee that versions before 0.7.0 installed ("helper" before 0.6.1).
fn remove_helper(dir: &Path) -> Result<()> {
    for sub in ["unsee", "helper"] {
        let p = dir.join(sub);
        if p.exists() {
            fs::remove_dir_all(&p).at(&p)?;
        }
    }
    Ok(())
}

/// Removes what `write_data` wrote; on Windows the data directory is also the installation directory,
/// so only the bundled files go there, not the command.
pub fn remove_data(dir: &Path) -> Result<Option<PathBuf>> {
    if !dir.exists() {
        return Ok(None);
    }
    remove_helper(dir)?;
    let docs = dir.join("docs");
    if docs.exists() {
        fs::remove_dir_all(&docs).at(&docs)?;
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
        for page in
            ["# Viber Desktop database", "# Codes of the database", "# Query samples", "# Viber versions and schemas"]
        {
            assert!(SCHEMA.contains(page) && LLMS_FULL.contains(page), "{page}");
        }
    }

    #[test]
    fn data_written_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("viberdb");
        fs::create_dir_all(dir.join("unsee")).unwrap();
        fs::write(dir.join("unsee").join("viberdb-unsee"), b"old").unwrap();
        let written = write_data(&dir).unwrap();
        assert!(written.contains(&dir.join("docs").join("llms.txt")));
        assert!(!dir.join("unsee").exists(), "the helper of an earlier version goes");
        assert_eq!(fs::read_to_string(dir.join("VERSION")).unwrap().trim(), env!("CARGO_PKG_VERSION"));
        assert_eq!(remove_data(&dir).unwrap(), Some(dir.clone()));
        assert!(!dir.exists());
    }
}
