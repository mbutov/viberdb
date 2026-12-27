//! Files of messages on disk: the stored path, the same name in the downloads folders, the md5 among the
//! downloads, the thumbnail; or the files of a backup copy.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use super::record::{Message, text_of};
use crate::base::hash::md5_file;
use crate::base::paths::show;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    File,
    Thumbnail,
    Missing,
}

impl Found {
    pub fn as_str(self) -> &'static str {
        match self {
            Found::File => "file",
            Found::Thumbnail => "thumbnail",
            Found::Missing => "missing",
        }
    }
}

/// Finds files of messages: the stored path, the same name in the downloads folders, the md5 of
/// fileInfo.FileHash among the downloads, the thumbnail (also inside a copied profile).
pub struct Attachments {
    dirs: Vec<PathBuf>,
    thumb_dir: PathBuf,
    /// a backup copy: its files by the key of the message (file, thumbnail); nothing else is looked at
    copy: Option<HashMap<String, CopyFiles>>,
    /// Downloaded files by size, listed once on first use.
    by_size: OnceCell<HashMap<u64, Vec<PathBuf>>>,
    /// md5 of the files hashed so far: only files of the size in question are read.
    hashed: RefCell<HashMap<PathBuf, Option<String>>>,
}

/// The file and the thumbnail of a message in a backup copy.
pub type CopyFiles = (Option<PathBuf>, Option<PathBuf>);

/// The file name of a stored path, also a Windows one (C:\\Users\\...\\file.jpg).
fn basename(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// Files under `dir` at any depth, skipping hidden files and directories.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        if t.is_dir() {
            walk(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

impl Attachments {
    /// The files of a profile: in the downloads folders, the thumbnails in `thumb_dir`.
    pub fn with_dirs(dirs: Vec<PathBuf>, thumb_dir: PathBuf) -> Attachments {
        Attachments { dirs, thumb_dir, copy: None, by_size: OnceCell::new(), hashed: RefCell::new(HashMap::new()) }
    }

    /// The files of a backup copy (spec 002) by the key of their message: only they are found.
    pub fn in_copy(copy: HashMap<String, CopyFiles>) -> Attachments {
        Attachments { copy: Some(copy), ..Attachments::with_dirs(Vec::new(), PathBuf::new()) }
    }

    fn by_size(&self) -> &HashMap<u64, Vec<PathBuf>> {
        self.by_size.get_or_init(|| {
            let mut files = Vec::new();
            for d in &self.dirs {
                walk(d, &mut files);
            }
            let mut index: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for p in files {
                if let Ok(m) = fs::metadata(&p) {
                    index.entry(m.len()).or_default().push(p);
                }
            }
            index
        })
    }

    fn md5_of(&self, p: &Path) -> Option<String> {
        if let Some(h) = self.hashed.borrow().get(p) {
            return h.clone();
        }
        let h = md5_file(p);
        self.hashed.borrow_mut().insert(p.to_path_buf(), h.clone());
        h
    }

    /// A downloaded file with this md5; only files of `size` are hashed when the size is known.
    fn find_by_md5(&self, md5: &str, size: Option<u64>) -> Option<PathBuf> {
        let index = self.by_size();
        let candidates: Vec<&PathBuf> = match size {
            Some(size) => index.get(&size).map(|v| v.iter().collect()).unwrap_or_default(),
            None => index.values().flatten().collect(),
        };
        candidates.into_iter().find(|p| self.md5_of(p).as_deref() == Some(md5)).cloned()
    }

    /// Every file of the downloads folders (none for a backup copy): what `attachments --orphans` compares with
    /// the files of messages (spec 010 FR-013).
    pub fn downloads(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = self.by_size().values().flatten().cloned().collect();
        out.sort();
        out
    }

    /// (path, found); ("", Missing) when nothing is on disk.
    pub fn resolve(&self, m: &Message) -> (String, Found) {
        if let Some(copy) = &self.copy {
            return match copy.get(&m.key()) {
                Some((Some(f), _)) => (show(f), Found::File),
                Some((None, Some(t))) => (show(t), Found::Thumbnail),
                _ => (String::new(), Found::Missing),
            };
        }
        if let Some(f) = self.find_file(m) {
            return (show(&f), Found::File);
        }
        match self.find_thumbnail(m) {
            Some(t) => (show(&t), Found::Thumbnail),
            None => (String::new(), Found::Missing),
        }
    }

    /// The file of a message, in a backup copy or on disk (the web interface, spec 022 research R7).
    pub fn file(&self, m: &Message) -> Option<PathBuf> {
        match &self.copy {
            Some(copy) => copy.get(&m.key()).and_then(|(f, _)| f.clone()),
            None => self.find_file(m),
        }
    }

    /// The thumbnail of a message, in a backup copy or on disk.
    pub fn thumbnail(&self, m: &Message) -> Option<PathBuf> {
        match &self.copy {
            Some(copy) => copy.get(&m.key()).and_then(|(_, t)| t.clone()),
            None => self.find_thumbnail(m),
        }
    }

    /// The file of a message on disk: the stored path, the same name in the downloads folders, a
    /// download with its md5 (and size).
    pub fn find_file(&self, m: &Message) -> Option<PathBuf> {
        let p = text_of(&m.payload_path);
        if !p.is_empty() {
            if Path::new(p).is_file() {
                return Some(PathBuf::from(p));
            }
            for d in &self.dirs {
                let q = d.join(basename(p));
                if q.is_file() {
                    return Some(q);
                }
            }
        }
        let md5 = m.file_md5.as_str();
        if md5.is_empty() {
            return None;
        }
        self.find_by_md5(md5, m.file_bytes())
    }

    /// The thumbnail of a message on disk: the stored path, or the same name in the thumbnails folder.
    pub fn find_thumbnail(&self, m: &Message) -> Option<PathBuf> {
        let t = text_of(&m.thumbnail_path);
        if t.is_empty() {
            return None;
        }
        [PathBuf::from(t), self.thumb_dir.join(basename(t))].into_iter().find(|q| q.is_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn attachment_by_md5_reads_only_files_of_its_size() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir_all(downloads.join("sub")).unwrap();
        fs::write(downloads.join("sub").join("renamed.jpg"), "photo").unwrap();
        fs::write(downloads.join("big.mp4"), "a much longer video file").unwrap();
        fs::write(downloads.join("other.txt"), "other").unwrap(); // same size, other content
        fs::write(downloads.join(".hidden"), "photo").unwrap();
        let att = Attachments::with_dirs(vec![downloads.clone()], d.path().join("Thumbnails"));
        let md5 = md5_file(&downloads.join("sub").join("renamed.jpg")).unwrap();
        let mut m = Message {
            payload_path: json!("/elsewhere/photo.jpg"),
            file_md5: md5,
            file_size: json!(5),
            ..Message::default()
        };
        let (path, found) = att.resolve(&m);
        assert_eq!((path, found), (show(&downloads.join("sub").join("renamed.jpg")), Found::File));
        assert!(att.hashed.borrow().len() <= 2); // the two files of 5 bytes, never the video
        m.file_size = json!(7);
        assert_eq!(att.resolve(&m).1, Found::Missing);
    }
}
