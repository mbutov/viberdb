//! The documentation the binary carries (through `files`), in English and Russian: `docs` prints it,
//! `install` writes it into the data directory, `uninstall` removes it.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use super::files;
use crate::base::error::{IoContext, Result, fail};
use crate::base::platform;
use crate::base::platform::home;

/// The language of the documentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ru];

    /// "en", "ru": the directory of its pages and the value of `docs --lang`.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }
}

/// The pages of the whole documentation (llms-full.txt), in the order of the site.
const PAGES: [&str; 14] = [
    "index", "install", "usage", "web", "backup", "profiles", "agents", "faq", "changes", "keys", "schema", "codes",
    "queries", "versions",
];
/// The pages of `docs schema` (spec 014 FR-007): the tables, the codes, the samples, the versions and
/// transitions.
const SCHEMA_PAGES: [&str; 4] = ["schema", "codes", "queries", "versions"];

/// A carried file; its absence is a fault of the build.
fn file(path: &str) -> Result<String> {
    match files::text(path) {
        Some(t) => Ok(t.into_owned()),
        None => fail(format!("the binary carries no {path}")),
    }
}

/// The short documentation for agents (llms.txt).
pub fn llms(lang: Lang) -> Result<String> {
    file(match lang {
        Lang::En => "llms.txt",
        Lang::Ru => "llms.ru.txt",
    })
}

/// The pages of `lang`, one after another.
fn joined(lang: Lang, pages: &[&str]) -> Result<String> {
    let mut full = String::new();
    for page in pages {
        full += &file(&format!("docs/{}/{page}.md", lang.code()))?;
        full += "\n";
    }
    Ok(full)
}

/// The pages of the documentation site in one file (llms-full.txt).
pub fn llms_full(lang: Lang) -> Result<String> {
    joined(lang, &PAGES)
}

/// The pages of the database: the tables, the codes, the query samples, the Viber versions and
/// transitions (`docs schema`).
pub fn schema(lang: Lang) -> Result<String> {
    joined(lang, &SCHEMA_PAGES)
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

/// Writes the bundled files into `dir` (the data directory): the documentation and VERSION; removes
/// the viberdb-unsee of earlier versions. Returns what was written.
pub fn write_data(dir: &Path) -> Result<Vec<PathBuf>> {
    remove_helper(dir)?;
    let mut written = Vec::new();
    for lang in Lang::ALL {
        // as on the site: English at the root, Russian under ru/
        let docs = if lang == Lang::En { dir.join("docs") } else { dir.join("docs").join(lang.code()) };
        fs::create_dir_all(&docs).at(&docs)?;
        for (name, text) in [("llms.txt", llms(lang)?), ("llms-full.txt", llms_full(lang)?)] {
            let p = docs.join(name);
            fs::write(&p, text).at(&p)?;
            written.push(p);
        }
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
    fn documentation_is_inside_in_both_languages() {
        let (full, db) = (llms_full(Lang::En).unwrap(), schema(Lang::En).unwrap());
        assert!(llms(Lang::En).unwrap().starts_with("# viberdb"));
        assert!(full.contains("# History of versions") && full.contains("# Keys of viber.db"));
        for page in
            ["# Viber Desktop database", "# Codes of the database", "# Query samples", "# Viber versions and schemas"]
        {
            assert!(db.contains(page) && full.contains(page), "{page}");
        }
        for lang in Lang::ALL {
            assert_eq!(Lang::from_code(lang.code()), Some(lang));
            let first = |t: String| t.lines().next().map(str::to_string);
            assert_eq!(first(llms(lang).unwrap()).as_deref(), Some("# viberdb"), "{lang:?}");
            let full = llms_full(lang).unwrap();
            for page in PAGES {
                let text = file(&format!("docs/{}/{page}.md", lang.code())).unwrap();
                assert!(full.contains(&text), "{lang:?} {page}");
            }
        }
        let ru = llms_full(Lang::Ru).unwrap();
        assert!(ru.contains("| 72 |") && ru != llms_full(Lang::En).unwrap());
        assert!(schema(Lang::Ru).unwrap().len() < ru.len());
    }

    #[test]
    fn data_written_and_removed() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("viberdb");
        fs::create_dir_all(dir.join("unsee")).unwrap();
        fs::write(dir.join("unsee").join("viberdb-unsee"), b"old").unwrap();
        let written = write_data(&dir).unwrap();
        assert!(written.contains(&dir.join("docs").join("llms.txt")));
        assert!(written.contains(&dir.join("docs").join("ru").join("llms-full.txt")));
        assert!(!dir.join("unsee").exists(), "the helper of an earlier version goes");
        assert_eq!(fs::read_to_string(dir.join("VERSION")).unwrap().trim(), env!("CARGO_PKG_VERSION"));
        assert_eq!(remove_data(&dir).unwrap(), Some(dir.clone()));
        assert!(!dir.exists());
    }
}
