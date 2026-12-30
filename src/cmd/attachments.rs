//! `attachments [CHAT]`: where the files of a chat (or of every chat) are, with filters; `--copy-to DIR` copies
//! them out; `--summary` totals; `--orphans` the downloads no message refers to (spec 010).
//!
//! This file runs the query and decides what each file of a message becomes; `records.rs` has the records,
//! `summary.rs` the totals of `--summary`, `copy.rs` the copies of `--copy-to`.

mod copy;
mod records;
mod summary;

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use clap::{Args, ValueEnum};

use self::copy::Copier;
use self::records::{Attachment, Orphan};
use self::summary::Groups;
use super::ctx::Origin;
use super::{Ctx, Status, time_arg};
use crate::base::error::Result;
use crate::history::{Attachments, Author, Chat, Data, Found, Message, Query};
use crate::out::Sink;
use crate::viber::codes::TypeSet;

#[derive(Args)]
pub struct Params {
    /// one chat (id, name, part of the name or phone of a direct chat); without it every chat, newest first
    pub chat: Option<String>,
    /// only these types: photo, video, voice, file (comma separated or repeated)
    #[arg(long = "type", value_name = "TYPE", value_delimiter = ',',
          value_parser = ["photo", "video", "voice", "file"])]
    pub types: Vec<String>,
    /// only files of this sender: a contact (id, name, part of the name, phone) or me
    #[arg(long, value_name = "CONTACT|me")]
    pub from: Option<String>,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// copy found files as DIR/YYYY-MM/<time>_<sender>.<ext> (without a chat: DIR/<chat id>/YYYY-MM/...)
    #[arg(long, value_name = "DIR")]
    pub copy_to: Option<String>,
    /// list only attachments not found on disk
    #[arg(long, conflicts_with = "found")]
    pub missing: bool,
    /// list only attachments found on disk (the file or its thumbnail)
    #[arg(long)]
    pub found: bool,
    /// only messages deleted in Viber (marked in a backup copy, whose files it keeps)
    #[arg(long)]
    pub deleted: bool,
    /// also the files of the downloads folders that no message refers to (status orphan)
    #[arg(long)]
    pub orphans: bool,
    /// totals by group (files, bytes, found, missing, ...) and a total row instead of the files
    #[arg(long, conflicts_with = "copy_to")]
    pub summary: bool,
    /// what --summary groups by
    #[arg(long, value_enum, value_name = "DIMENSION", default_value = "type", requires = "summary")]
    pub by: By,
}

/// The dimension of `--summary`.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum By {
    Chat,
    Type,
    From,
    Month,
}

/// Where the file of a message is (FR-003): found, its thumbnail only, missing, or not looked for (no profile).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Found(Found),
    NoProfile,
    /// a file of the downloads folders no message refers to (FR-013)
    Orphan,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            State::Found(f) => f.as_str(),
            State::NoProfile => "no_profile",
            State::Orphan => "orphan",
        }
    }
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let att = o.attachments();
    let chat = p.chat.as_deref().filter(|c| !c.is_empty()).map(|c| o.data.resolve_chat(c)).transpose()?;
    let profile = match &o.origin {
        Origin::Live(l) => Some(l.profile.path.clone()),
        _ => None,
    };
    if p.orphans && !matches!(o.origin, Origin::Live(_)) {
        sink.note("viberdb: --orphans looks at the downloads folders of a Viber profile; there are none here");
    }
    list(&o.data, (att.as_ref(), profile.as_deref()), chat.as_ref(), p, sink)?;
    Ok(Status::Ok)
}

/// How many files were found, and copied with --copy-to.
#[derive(Default)]
struct Counts {
    files: usize,
    thumbs: usize,
    absent: usize,
    no_profile: usize,
}

/// The query of the files: the chat, the period, the sender, the types, deleted ones.
fn query_parts(data: &Data, p: &Params) -> Result<(Option<Author>, Option<TypeSet>)> {
    let from = p.from.as_deref().filter(|f| !f.is_empty()).map(|f| data.resolve_author(f)).transpose()?;
    let types = (!p.types.is_empty()).then(|| {
        let mut t = TypeSet::default();
        for n in &p.types {
            t.add(n);
        }
        t
    });
    Ok((from, types))
}

/// The files of a chat (or of every chat, newest first), copied into `p.copy_to` when it is given; `att`:
/// where files are looked for (None: no profile), `profile`: a directory `--copy-to` must not be in.
fn list(
    data: &Data,
    (att, profile): (Option<&Attachments>, Option<&Path>),
    chat: Option<&Chat>,
    p: &Params,
    sink: &mut dyn Sink,
) -> Result<()> {
    let copy_to = p.copy_to.as_deref().filter(|d| !d.is_empty());
    let mut copier = copy_to.map(|d| Copier::new(d, profile, chat.is_none())).transpose()?;
    let mut n = Counts::default();
    let (from, types) = query_parts(data, p)?;
    let ids = chat.map(|c| vec![c.id]);
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        deleted: p.deleted,
        from: from.as_ref(),
        types: types.as_ref(),
        newest_first: chat.is_none(),
        ..Default::default()
    };
    let mut groups = p.summary.then(Groups::default);
    if groups.is_none() {
        sink.columns(&records::columns());
    }
    let mut referenced = HashSet::new();
    data.messages(&q, |m| {
        if !m.has_file() {
            return Ok(());
        }
        let (path, state) = state_of(att, &m);
        n.see(state, &path, &mut referenced);
        if !wanted(p, state) {
            return Ok(());
        }
        if let Some(g) = &mut groups {
            g.add(&m, state, &path, p.by);
            return Ok(());
        }
        let copied = match &mut copier {
            Some(c) if !path.is_empty() => c.copy(&m, &path, state)?,
            _ => String::new(),
        };
        sink.record(&Attachment { m: &m, path: &path, status: state, copied: &copied })
    })?;
    let orphans = match (p.orphans, att) {
        (true, Some(a)) => orphans(data, a, &referenced)?,
        _ => Vec::new(),
    };
    if let Some(g) = groups {
        return g.write(data, &orphans, p.by, sink);
    }
    for path in &orphans {
        sink.record(&Orphan { path })?;
    }
    let copies = copier.map_or_else(String::new, |c| format!("; copied {}, already there {}", c.fresh, c.already));
    let orphan = if p.orphans { format!(", orphans {}", orphans.len()) } else { String::new() };
    sink.note(&format!("{}{orphan}{copies}", n.line()));
    Ok(())
}

/// Where the file of a message is: looked for with `att`, not looked for without a profile.
fn state_of(att: Option<&Attachments>, m: &Message) -> (String, State) {
    match att {
        Some(a) => {
            let (path, found) = a.resolve(m);
            (path, State::Found(found))
        }
        None => (String::new(), State::NoProfile),
    }
}

/// Whether `--found` and `--missing` take a file of this state.
fn wanted(p: &Params, state: State) -> bool {
    match state {
        State::Found(Found::Missing) => !p.found,
        State::Found(_) => !p.missing,
        State::NoProfile | State::Orphan => !p.missing && !p.found,
    }
}

impl Counts {
    /// One more file in `state`; a found file or thumbnail is referenced by the history (for `--orphans`).
    fn see(&mut self, state: State, path: &str, referenced: &mut HashSet<PathBuf>) {
        match state {
            State::Found(Found::File) => {
                self.files += 1;
                referenced.insert(PathBuf::from(path));
            }
            State::Found(Found::Thumbnail) => {
                self.thumbs += 1;
                referenced.insert(PathBuf::from(path));
            }
            State::Found(Found::Missing) => self.absent += 1,
            State::NoProfile | State::Orphan => self.no_profile += 1,
        }
    }

    /// The line of stderr after the list.
    fn line(&self) -> String {
        let no_profile = if self.no_profile > 0 {
            format!(", not looked for (no profile) {}", self.no_profile)
        } else {
            String::new()
        };
        format!("files {}, thumbnails only {}, missing {}{no_profile}", self.files, self.thumbs, self.absent)
    }
}

/// The files of the downloads folders that no message of the history refers to (FR-013): every message with a
/// file is resolved, not only those of the filters; a thumbnail kept there belongs to its message.
fn orphans(data: &Data, att: &Attachments, seen: &HashSet<PathBuf>) -> Result<Vec<PathBuf>> {
    let mut referenced = seen.clone();
    data.messages(&Query::default(), |m| {
        if m.has_file()
            && let (path, Found::File | Found::Thumbnail) = att.resolve(&m)
        {
            referenced.insert(PathBuf::from(path));
        }
        Ok(())
    })?;
    Ok(att.downloads().into_iter().filter(|f| !referenced.contains(f)).collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::{Value, json};

    use super::*;
    use crate::base::paths::show;
    use crate::history::fixtures::make_db;
    use crate::out::{Format, captured};

    fn params(copy_to: &Path, missing: bool) -> Params {
        Params {
            chat: Some("10".into()),
            types: Vec::new(),
            from: None,
            since: None,
            until: None,
            copy_to: Some(show(copy_to)),
            missing,
            found: false,
            deleted: false,
            orphans: false,
            summary: false,
            by: By::Type,
        }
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
        list(&data, (Some(&att), None), Some(&chat), &params(&copy_to, true), &mut out).unwrap();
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
            list(&data, (Some(&att), None), Some(&chat), &params(&copy_to, false), &mut out).unwrap();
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
}
