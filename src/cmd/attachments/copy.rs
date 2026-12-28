//! `attachments --copy-to DIR`: the copies of the files of messages, named by their time and sender.

use std::fs;
use std::path::{Path, PathBuf};

use super::State;
use crate::base::error::{IoContext, Result, fail};
use crate::base::hash::md5_file;
use crate::base::json::plain;
use crate::base::paths::{extension, show};
use crate::cmd::render::chars;
use crate::history::{Found, Message};

/// Copies of files as DIR/YYYY-MM/<time>_<sender>.<ext> (without a chat in DIR/<chat id>/); a file copied by
/// an earlier run is reused, another file of the same name gets `_N`.
pub(super) struct Copier {
    dir: PathBuf,
    per_chat: bool,
    /// files copied by this run
    pub(super) fresh: usize,
    /// files an earlier run copied, reused
    pub(super) already: usize,
}

impl Copier {
    /// `profile`: the Viber profile, which DIR must not be in (FR-012).
    pub(super) fn new(dir: &str, profile: Option<&Path>, per_chat: bool) -> Result<Copier> {
        let dir = crate::base::paths::abspath(PathBuf::from(dir));
        if let Some(profile) = profile {
            let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
            if real(&dir).starts_with(real(profile)) || dir.starts_with(profile) {
                return fail(format!(
                    "{} is inside the Viber profile {}: viberdb never writes there; choose another directory",
                    dir.display(),
                    profile.display()
                ));
            }
        }
        crate::base::paths::create_private_dir(&dir).at(&dir)?;
        Ok(Copier { dir, per_chat, fresh: 0, already: 0 })
    }

    /// The copy of the file `path` of a message: its path.
    pub(super) fn copy(&mut self, m: &Message, path: &str, state: State) -> Result<String> {
        let time = &m.time;
        let ext = match extension(path) {
            "" => extension(&plain(&m.file_name)).to_string(),
            e => e.to_string(),
        };
        let safe: String = m.sender.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(30).collect();
        let name = format!(
            "{}_{safe}{}",
            time.replace(':', "").replace(' ', "_"),
            if state == State::Found(Found::Thumbnail) { "_thumb" } else { "" }
        );
        let mut dir = self.dir.clone();
        if self.per_chat {
            dir = dir.join(plain(&m.chat_id));
        }
        let base = dir.join(chars(time, 7)).join(name);
        let mut target = format!("{}{ext}", show(&base));
        let mut n = 1;
        // a file copied by an earlier run is reused: same size and md5
        while Path::new(&target).exists() {
            if same_file(Path::new(path), Path::new(&target)) {
                self.already += 1;
                return Ok(target);
            }
            n += 1;
            target = format!("{}_{n}{ext}", show(&base));
        }
        if let Some(parent) = Path::new(&target).parent() {
            crate::base::paths::create_private_dir(parent).at(parent)?;
        }
        copy2(Path::new(path), Path::new(&target))?;
        crate::base::paths::chmod(Path::new(&target), 0o600).at(Path::new(&target))?;
        self.fresh += 1;
        Ok(target)
    }
}

/// Copy contents, permissions and modification time.
fn copy2(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).at(from)?;
    if let Ok(mtime) = fs::metadata(from).and_then(|m| m.modified()) {
        let _ = fs::File::options().write(true).open(to).and_then(|f| f.set_modified(mtime));
    }
    Ok(())
}

/// Whether two files have the same size and contents (md5).
fn same_file(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    if size(a).is_none() || size(a) != size(b) {
        return false;
    }
    let md5 = md5_file(a);
    md5.is_some() && md5 == md5_file(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_like_splitext() {
        assert_eq!(extension("/a/b.jpg"), ".jpg");
        assert_eq!(extension("/a/.hidden"), "");
        assert_eq!(extension("a.tar.gz"), ".gz");
        assert_eq!(extension("noext"), "");
        assert_eq!(extension(r"C:\Users\john.smith\Documents\ViberDownloads\README"), "");
        assert_eq!(extension(r"C:\Users\john.smith\photo.JPG"), ".JPG");
        assert_eq!(extension(r"x.\..\..\evil"), "", "the sender's name cannot climb directories");
        assert_eq!(extension("x./../../evil"), "");
        assert_eq!(extension("a.b c"), "");
        assert_eq!(extension("archive.verylongextension"), "");
    }
}
