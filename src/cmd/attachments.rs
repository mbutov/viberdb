//! `attachments CHAT`: where the files of a chat are; `--copy-to DIR` copies them out.

use std::fs;
use std::path::{Path, PathBuf};

use clap::Args;
use serde_json::{Map, Value};

use super::render::chars;
use super::{Ctx, Status, time_arg};
use crate::base::error::{IoContext, Result, fail};
use crate::base::hash::md5_file;
use crate::base::json::{plain, truthy};
use crate::base::paths::{extension, show};
use crate::history::{Attachments, Chat, Data, Found, Message, Query};
use crate::out::{Record, Sink};

#[derive(Args)]
pub struct Params {
    pub chat: String,
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// copy found files as DIR/YYYY-MM/<time>_<sender>.<ext>
    #[arg(long, value_name = "DIR")]
    pub copy_to: Option<String>,
    /// list only attachments not found on disk
    #[arg(long)]
    pub missing: bool,
    /// only messages deleted in Viber (marked in a backup copy, whose files it keeps)
    #[arg(long)]
    pub deleted: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let Some(att) = o.attachments() else {
        return fail("attachments need a profile: the files are found next to it (not with --plain)");
    };
    let chat = o.data.resolve_chat(&p.chat)?;
    list(&o.data, &att, &chat, p, sink)?;
    Ok(Status::Ok)
}

/// How many files were found, and copied with --copy-to.
#[derive(Default)]
struct Counts {
    files: usize,
    thumbs: usize,
    absent: usize,
}

/// The files of a chat, copied into `p.copy_to` when it is given.
fn list(data: &Data, att: &Attachments, chat: &Chat, p: &Params, sink: &mut dyn Sink) -> Result<()> {
    let mut copier = p.copy_to.as_deref().filter(|d| !d.is_empty()).map(Copier::new).transpose()?;
    let mut n = Counts::default();
    let q = Query {
        chat_ids: Some(&[chat.id]),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        deleted: p.deleted,
        ..Default::default()
    };
    data.messages(&q, |m| {
        if !m.has_file() {
            return Ok(());
        }
        let (path, kind) = att.resolve(&m);
        match kind {
            Found::File => n.files += 1,
            Found::Thumbnail => n.thumbs += 1,
            Found::Missing => n.absent += 1,
        }
        if p.missing && kind != Found::Missing {
            return Ok(());
        }
        let copied = match &mut copier {
            Some(c) if !path.is_empty() => c.copy(&m, &path, kind)?,
            _ => String::new(),
        };
        sink.record(&Attachment { m: &m, path: &path, status: kind, copied: &copied })
    })?;
    let copies = copier.map_or_else(String::new, |c| format!("; copied {}, already there {}", c.fresh, c.already));
    sink.note(&format!("files {}, thumbnails only {}, missing {}{copies}", n.files, n.thumbs, n.absent));
    Ok(())
}

/// The record of a file of a message: where it is, where it was copied.
struct Attachment<'a> {
    m: &'a Message,
    path: &'a str,
    status: Found,
    copied: &'a str,
}

impl Record for Attachment<'_> {
    fn json(&self) -> Map<String, Value> {
        let m = self.m;
        let mut d = Map::new();
        d.insert("time".into(), Value::from(m.time.clone()));
        d.insert("sender".into(), Value::from(m.sender.clone()));
        d.insert("type".into(), Value::from(m.kind.clone()));
        d.insert("file_name".into(), m.file_name.clone());
        d.insert("status".into(), Value::from(self.status.as_str()));
        d.insert("path".into(), Value::from(self.path));
        d.insert("copied_to".into(), Value::from(self.copied));
        d.insert("token".into(), m.token.clone());
        d
    }

    fn text(&self) -> String {
        let m = self.m;
        let what = if truthy(&m.file_name) { plain(&m.file_name) } else { m.kind.clone() };
        format!(
            "{}  {:9}  {:20}  {what}  {}",
            m.time,
            self.status.as_str(),
            chars(&m.sender, 20),
            if self.copied.is_empty() { self.path } else { self.copied }
        )
    }
}

/// Copies of files as DIR/YYYY-MM/<time>_<sender>.<ext>; a file copied by an earlier run is reused.
struct Copier {
    dir: PathBuf,
    fresh: usize,
    already: usize,
}

impl Copier {
    fn new(dir: &str) -> Result<Copier> {
        let dir = PathBuf::from(dir);
        fs::create_dir_all(&dir).at(&dir)?;
        Ok(Copier { dir, fresh: 0, already: 0 })
    }

    /// The copy of the file `path` of a message: its path.
    fn copy(&mut self, m: &Message, path: &str, kind: Found) -> Result<String> {
        let time = &m.time;
        let ext = match extension(path) {
            "" => extension(&plain(&m.file_name)).to_string(),
            e => e.to_string(),
        };
        let safe: String = m.sender.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(30).collect();
        let name = format!(
            "{}_{safe}{}",
            time.replace(':', "").replace(' ', "_"),
            if kind == Found::Thumbnail { "_thumb" } else { "" }
        );
        let base = self.dir.join(chars(time, 7)).join(name);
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
            fs::create_dir_all(parent).at(parent)?;
        }
        copy2(Path::new(path), Path::new(&target))?;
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
    use crate::history::fixtures::make_db;
    use crate::out::{Format, captured};
    use serde_json::json;

    fn params(copy_to: &Path, missing: bool) -> Params {
        Params { chat: "10".into(), since: None, until: None, copy_to: Some(show(copy_to)), missing, deleted: false }
    }

    #[test]
    fn attachments_missing_copies_nothing() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir(&downloads).unwrap();
        fs::write(downloads.join("a.jpg"), "jpg").unwrap();
        let db = d.path().join("files.db");
        make_db(
            &db,
            &[
                ("", Some(json!({"fileInfo": {"FileName": "a.jpg"}})), Some("/elsewhere/a.jpg")),
                ("", Some(json!({"fileInfo": {"FileName": "b.jpg"}})), Some("/elsewhere/b.jpg")),
            ],
        );
        let data = Data::open(&db, None).unwrap();
        let att = Attachments::with_dirs(vec![downloads], d.path().join("Thumbnails"));
        let chat = data.resolve_chat("10").unwrap();
        let copy_to = d.path().join("out");
        let (mut out, w, _) = captured(Format::Json);
        list(&data, &att, &chat, &params(&copy_to, true), &mut out).unwrap();
        out.flush().unwrap();
        let names: Vec<String> =
            w.text().lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["file_name"].to_string()).collect();
        assert_eq!(names, ["\"b.jpg\""]);
        assert_eq!(fs::read_dir(&copy_to).unwrap().count(), 0);
    }

    #[test]
    fn copy_to_twice_copies_once() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir(&downloads).unwrap();
        fs::write(downloads.join("a.jpg"), "jpg").unwrap();
        let db = d.path().join("files.db");
        make_db(&db, &[("", Some(json!({"fileInfo": {"FileName": "a.jpg"}})), Some("/elsewhere/a.jpg"))]);
        let data = Data::open(&db, None).unwrap();
        let att = Attachments::with_dirs(vec![downloads], d.path().join("Thumbnails"));
        let chat = data.resolve_chat("10").unwrap();
        let copy_to = d.path().join("out");
        let copied = || {
            let (mut out, w, _) = captured(Format::Json);
            list(&data, &att, &chat, &params(&copy_to, false), &mut out).unwrap();
            out.flush().unwrap();
            serde_json::from_str::<Value>(w.text().trim()).unwrap()["copied_to"].clone()
        };
        let first = copied();
        assert_eq!(copied(), first);
        let mut all = Vec::new();
        for month in fs::read_dir(&copy_to).unwrap() {
            all.extend(fs::read_dir(month.unwrap().path()).unwrap().map(|e| e.unwrap().file_name()));
        }
        assert_eq!(all.len(), 1);
    }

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
