//! Copies of attachments in the export (spec 003 FR-005, FR-006, research R5): stable names made of the time
//! and the key of the message, a file already copied is not written again. For the archive of the web interface
//! the files are only listed (`Store`): it reads them where they are.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::dir::PART;
use crate::base::error::{IoContext, Result};
use crate::base::json::plain;
use crate::base::paths::{self, extension, with_suffix};
use crate::history::{Found, Message};

/// Extensions a browser would open as a page or a script from the export: such a copy gets `.txt` after
/// its extension, so a click shows its text instead of running it.
const ACTIVE: [&str; 12] =
    [".html", ".htm", ".xhtml", ".shtml", ".svg", ".svgz", ".xml", ".xsl", ".mht", ".mhtml", ".js", ".hta"];

/// The name of the copy of a message file, relative to the chat directory:
/// `files/YYYY-MM/YYYYMMDD-HHMMSS_<key>[_thumb]<ext>`; nothing from the conversation but the extension, and
/// that only of letters and digits.
pub fn copy_name(m: &Message, source: &str, thumb: bool) -> String {
    let t: String = m.time.chars().filter(char::is_ascii_digit).collect();
    let (date, clock) = (t.get(0..8).unwrap_or("00000000"), t.get(8..14).unwrap_or("000000"));
    let month = format!("{}-{}", &date[0..4], &date[4..6]);
    let name = plain(&m.file_name);
    let ext = match extension(source) {
        "" => extension(&name),
        e => e,
    };
    let ext = if ACTIVE.iter().any(|a| a.eq_ignore_ascii_case(ext)) { format!("{ext}.txt") } else { ext.to_string() };
    let key: String = m.key().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    format!("files/{month}/{date}-{clock}_{key}{}{ext}", if thumb { "_thumb" } else { "" })
}

/// What happened to the files of a run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// copied by this run
    pub files: usize,
    /// already in the export (same size)
    pub already: usize,
    /// not found on disk, or no profile
    pub missing: usize,
    /// bytes copied by this run
    pub bytes: u64,
}

/// The attachment of a message in the export: its state and the copy relative to the export directory.
pub struct Copied {
    pub status: &'static str,
    pub file_path: Option<String>,
}

/// Where the files of an export go; their names are relative to the export directory, with `/`.
pub struct Store<'a> {
    dir: &'a Path,
    /// the files listed instead of copied: where each is, and its size
    plan: Option<BTreeMap<String, (PathBuf, u64)>>,
}

impl<'a> Store<'a> {
    /// Copies the files into the export directory `dir`; with `plan` only lists them (`dir` is then a new export:
    /// none of them is there yet).
    pub fn new(dir: &'a Path, plan: bool) -> Store<'a> {
        Store { dir, plan: plan.then(BTreeMap::new) }
    }

    /// Takes the file `source` as `name` unless one of the same size is there; its size and whether it was taken.
    fn put(&mut self, source: &Path, name: &str) -> Result<(u64, bool)> {
        let size = fs::metadata(source).at(source)?.len();
        let target = self.dir.join(name);
        let there = match &self.plan {
            Some(p) => p.get(name).is_some_and(|(_, s)| *s == size),
            None => fs::metadata(&target).is_ok_and(|t| t.len() == size),
        };
        if there {
            return Ok((size, false));
        }
        match &mut self.plan {
            Some(p) => {
                // a file that cannot be read fails the export here, as its copy would, not in the middle of the archive
                fs::File::open(source).at(source)?;
                p.insert(name.to_string(), (source.to_path_buf(), size));
            }
            None => copy_whole(source, &target)?,
        }
        Ok((size, true))
    }

    /// Takes the file `name` out of the export.
    pub fn remove(&mut self, name: &str) {
        match &mut self.plan {
            Some(p) => {
                p.remove(name);
            }
            None => {
                let _ = fs::remove_file(self.dir.join(name));
            }
        }
    }

    /// The files listed: the name in the export and where the file is; none when they were copied.
    pub fn listed(self) -> Vec<(String, PathBuf)> {
        self.plan.into_iter().flatten().map(|(name, (source, _))| (name, source)).collect()
    }
}

/// Takes the file of `m` found at `source` (in state `found`) into the export; `rel` is the chat directory
/// relative to the export directory.
pub fn copy(
    m: &Message,
    (source, found): (&str, Found),
    rel: &str,
    (store, n): (&mut Store<'_>, &mut Counts),
) -> Result<Copied> {
    if found == Found::Missing || source.is_empty() {
        n.missing += 1;
        return Ok(Copied { status: found.as_str(), file_path: None });
    }
    let name = format!("{rel}/{}", copy_name(m, source, found == Found::Thumbnail));
    match store.put(Path::new(source), &name)? {
        (_, false) => n.already += 1,
        (size, true) => {
            n.files += 1;
            n.bytes += size;
        }
    }
    Ok(Copied { status: found.as_str(), file_path: Some(name) })
}

/// Takes the avatar `source` of `key` (`contact-<id>`, `chat-<id>`) into `<rel>/avatars/` unless the same
/// size is there; returns the copy relative to the export directory.
pub fn copy_avatar(source: &Path, key: &str, rel: &str, store: &mut Store<'_>) -> Result<String> {
    let ext = match extension(&source.to_string_lossy()) {
        "" => ".jpg".to_string(),
        e if ACTIVE.iter().any(|a| a.eq_ignore_ascii_case(e)) => format!("{e}.txt"),
        e => e.to_string(),
    };
    let name = format!("{rel}/avatars/{key}{ext}");
    store.put(source, &name)?;
    Ok(name)
}

/// Copies a file through `<target>.part`, private, renamed at the end (FR-011, FR-013).
fn copy_whole(from: &Path, to: &Path) -> Result<()> {
    if let Some(parent) = to.parent() {
        paths::create_private_dir(parent).at(parent)?;
    }
    let part = with_suffix(to, PART);
    fs::copy(from, &part).at(from)?;
    paths::chmod(&part, 0o600).at(&part)?;
    fs::rename(&part, to).at(to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn msg(file_name: &str) -> Message {
        Message {
            time: "2026-08-15 09:05:07".into(),
            token: json!(12345),
            file_name: Value::from(file_name),
            ..Default::default()
        }
    }

    #[test]
    fn copy_names_carry_no_names_from_the_conversation() {
        let m = msg("../../etc/passwd");
        assert_eq!(copy_name(&m, "", false), "files/2026-08/20260815-090507_12345");
        assert_eq!(copy_name(&msg("Мой отчёт.PDF"), "", false), "files/2026-08/20260815-090507_12345.PDF");
        assert_eq!(
            copy_name(&msg("a.jpg"), "/x/Thumbnails/abc.jpg", true),
            "files/2026-08/20260815-090507_12345_thumb.jpg"
        );
        assert_eq!(copy_name(&msg("x.\\..\\evil"), "", false), "files/2026-08/20260815-090507_12345");
        assert_eq!(copy_name(&msg("page.HTML"), "", false), "files/2026-08/20260815-090507_12345.HTML.txt");
        assert_eq!(copy_name(&msg("pic.svg"), "", false), "files/2026-08/20260815-090507_12345.svg.txt");
        let no_token = Message { token: Value::Null, chat_id: json!(7), ts: json!(1000), ..msg("a.jpg") };
        assert_eq!(copy_name(&no_token, "", false), "files/2026-08/20260815-090507_c7-1000.jpg");
    }

    #[test]
    fn a_file_is_copied_once() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.jpg");
        fs::write(&src, "jpeg").unwrap();
        let out = d.path().join("out");
        let mut store = Store::new(&out, false);
        let mut n = Counts::default();
        let s = src.to_string_lossy().to_string();
        let c = copy(&msg("a.jpg"), (&s, Found::File), "10", (&mut store, &mut n)).unwrap();
        assert_eq!(c.file_path.as_deref(), Some("10/files/2026-08/20260815-090507_12345.jpg"));
        copy(&msg("a.jpg"), (&s, Found::File), "10", (&mut store, &mut n)).unwrap();
        assert_eq!(n, Counts { files: 1, already: 1, missing: 0, bytes: 4 });
        let gone = copy(&msg("b.jpg"), ("", Found::Missing), "10", (&mut store, &mut n)).unwrap();
        assert_eq!((gone.status, gone.file_path), ("missing", None));
        assert_eq!(n.missing, 1);
    }

    #[test]
    fn a_plan_lists_the_files_and_copies_nothing() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.jpg");
        fs::write(&src, "jpeg").unwrap();
        let out = d.path().join("out");
        let mut store = Store::new(&out, true);
        assert_eq!(store.put(&src, "10/a.jpg").unwrap(), (4, true));
        assert_eq!(store.put(&src, "10/a.jpg").unwrap(), (4, false), "the same size again");
        assert_eq!(store.put(&src, "10/b.jpg").unwrap(), (4, true));
        store.remove("10/b.jpg");
        assert!(store.put(&d.path().join("none"), "10/c.jpg").is_err());
        assert_eq!(store.listed(), [("10/a.jpg".to_string(), src)]);
        assert!(!out.exists());
    }
}
