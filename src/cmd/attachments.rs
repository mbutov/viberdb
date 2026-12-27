//! `attachments [CHAT]`: where the files of a chat (or of every chat) are, with filters; `--copy-to DIR` copies
//! them out; `--summary` totals; `--orphans` the downloads no message refers to (spec 010).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::ctx::Origin;
use super::render::chars;
use super::{Ctx, Status, time_arg};
use crate::base::error::{IoContext, Result, fail};
use crate::base::hash::md5_file;
use crate::base::json::{plain, truthy};
use crate::base::paths::{extension, show};
use crate::history::{Attachments, Author, Chat, Data, Found, Message, Query, ts_local};
use crate::out::{Record, Row, Sink};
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
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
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

/// The record of a file of a message: where it is, where it was copied.
struct Attachment<'a> {
    m: &'a Message,
    path: &'a str,
    status: State,
    copied: &'a str,
}

/// The size of a file on disk, if it is there.
fn disk_size(path: &str) -> Option<u64> {
    (!path.is_empty()).then(|| fs::metadata(path).ok().map(|m| m.len())).flatten()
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
        // spec 010: the fields added after those of before
        d.insert("chat_id".into(), m.chat_id.clone());
        d.insert("chat".into(), Value::from(m.chat.clone()));
        d.insert("file_size".into(), m.file_bytes().map_or(Value::Null, Value::from));
        d.insert("disk_size".into(), disk_size(self.path).map_or(Value::Null, Value::from));
        d.insert("forwarded".into(), m.forwarded.map_or(Value::Null, Value::Bool));
        if let Some(del) = &m.deleted {
            d.insert("deleted_in_viber".into(), Value::from(del.noticed.clone()));
            d.insert("deleted_for".into(), Value::from(del.scope.clone()));
        }
        d
    }

    fn text(&self) -> String {
        let m = self.m;
        let what = if truthy(&m.file_name) { plain(&m.file_name) } else { m.kind.clone() };
        format!(
            "{}  {:10}  {:20}  {what}  {}",
            m.time,
            self.status.as_str(),
            chars(&m.sender, 20),
            if self.copied.is_empty() { self.path } else { self.copied }
        )
    }
}

/// The record of a file of the downloads folders no message refers to.
struct Orphan<'a> {
    path: &'a Path,
}

impl Record for Orphan<'_> {
    fn json(&self) -> Map<String, Value> {
        let meta = fs::metadata(self.path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        let ts = mtime.map(|d| i64::try_from(d.as_millis()).unwrap_or(0));
        let mut d = Map::new();
        d.insert("time".into(), Value::from(ts.map_or_else(String::new, |t| ts_local(&Value::from(t)))));
        d.insert("sender".into(), Value::from(""));
        d.insert("type".into(), Value::from("orphan"));
        d.insert("file_name".into(), Value::from(self.path.file_name().map(|n| n.to_string_lossy().into_owned())));
        d.insert("status".into(), Value::from(State::Orphan.as_str()));
        d.insert("path".into(), Value::from(show(self.path)));
        d.insert("copied_to".into(), Value::from(""));
        d.insert("token".into(), Value::Null);
        d.insert("chat_id".into(), Value::Null);
        d.insert("chat".into(), Value::from(""));
        d.insert("file_size".into(), Value::Null);
        d.insert("disk_size".into(), meta.map_or(Value::Null, |m| Value::from(m.len())));
        d.insert("forwarded".into(), Value::Null);
        d
    }

    fn text(&self) -> String {
        format!("{:16}  {:10}  {:20}  {}", "", "orphan", "", show(self.path))
    }
}

/// The totals of one group of `--summary` (FR-005, FR-006).
#[derive(Default)]
struct Total {
    files: u64,
    bytes: u64,
    no_size: u64,
    found: u64,
    /// the files on disk of the group, each once (FR-006)
    disk: HashMap<PathBuf, u64>,
    thumbnails: u64,
    missing: u64,
    no_profile: u64,
    first: i64,
    last: i64,
}

impl Total {
    fn add(&mut self, m: &Message, state: State, path: &str) {
        let ts = m.ts_ms();
        if self.files == 0 {
            (self.first, self.last) = (ts, ts);
        }
        self.files += 1;
        match m.file_bytes() {
            Some(b) => self.bytes += b,
            None => self.no_size += 1,
        }
        match state {
            State::Found(Found::File) => {
                self.found += 1;
                if let Some(size) = disk_size(path) {
                    self.disk.insert(PathBuf::from(path), size);
                }
            }
            State::Found(Found::Thumbnail) => self.thumbnails += 1,
            State::Found(Found::Missing) => self.missing += 1,
            State::NoProfile | State::Orphan => self.no_profile += 1,
        }
        self.first = self.first.min(ts);
        self.last = self.last.max(ts);
    }

    fn merge(&mut self, o: &Total) {
        if self.files == 0 {
            (self.first, self.last) = (o.first, o.last);
        }
        self.files += o.files;
        self.bytes += o.bytes;
        self.no_size += o.no_size;
        self.found += o.found;
        self.disk.extend(o.disk.iter().map(|(p, s)| (p.clone(), *s)));
        self.thumbnails += o.thumbnails;
        self.missing += o.missing;
        self.no_profile += o.no_profile;
        self.first = self.first.min(o.first);
        self.last = self.last.max(o.last);
    }

    fn fields(&self, d: &mut Map<String, Value>) {
        let (first, last) = if self.files == 0 {
            (String::new(), String::new())
        } else {
            (ts_local(&Value::from(self.first)), ts_local(&Value::from(self.last)))
        };
        for (k, v) in [("files", self.files), ("bytes", self.bytes), ("unsized", self.no_size), ("found", self.found)] {
            d.insert(k.into(), Value::from(v));
        }
        d.insert("disk_bytes".into(), Value::from(self.disk.values().sum::<u64>()));
        for (k, v) in [("thumbnails", self.thumbnails), ("missing", self.missing), ("no_profile", self.no_profile)] {
            d.insert(k.into(), Value::from(v));
        }
        d.insert("first".into(), Value::from(first));
        d.insert("last".into(), Value::from(last));
    }
}

/// The groups of `--summary` by their key.
#[derive(Default)]
struct Groups {
    by_key: HashMap<String, (Value, Total)>,
}

impl Groups {
    fn add(&mut self, m: &Message, state: State, path: &str, by: By) {
        let (key, value) = match by {
            By::Chat => (plain(&m.chat_id), m.chat_id.clone()),
            By::Type => (m.kind.clone(), Value::from(m.kind.clone())),
            By::From => (m.sender.clone(), Value::from(m.sender.clone())),
            By::Month => {
                let month: String = m.time.chars().take(7).collect();
                (month.clone(), Value::from(month))
            }
        };
        self.by_key.entry(key).or_insert_with(|| (value, Total::default())).1.add(m, state, path);
    }

    /// The rows, the most files first, then the orphans (with `--orphans`) and the total row.
    fn write(self, data: &Data, orphans: &[PathBuf], by: By, sink: &mut dyn Sink) -> Result<()> {
        let names: HashMap<i64, String> = data.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let mut rows: Vec<(String, (Value, Total))> = self.by_key.into_iter().collect();
        rows.sort_by(|a, b| b.1.1.files.cmp(&a.1.1.files).then(a.0.cmp(&b.0)));
        let mut all = Total::default();
        let dimension = match by {
            By::Chat => "chat_id",
            By::Type => "type",
            By::From => "sender",
            By::Month => "month",
        };
        for (_, (value, t)) in &rows {
            all.merge(t);
            let mut d = Map::new();
            d.insert(dimension.into(), value.clone());
            if by == By::Chat {
                let name = value.as_i64().and_then(|i| names.get(&i)).cloned().unwrap_or_default();
                d.insert("chat".into(), Value::from(name));
            }
            sink.record(&group_row(d, t, "group"))?;
        }
        if !orphans.is_empty() {
            let mut t = Total::default();
            for f in orphans {
                t.found += 1;
                t.files += 1;
                t.no_size += 1;
                t.disk.insert(f.clone(), fs::metadata(f).map_or(0, |m| m.len()));
            }
            let mut d = Map::new();
            d.insert(dimension.into(), Value::Null);
            sink.record(&group_row(d, &t, "orphans"))?;
        }
        let mut d = Map::new();
        d.insert(dimension.into(), Value::Null);
        sink.record(&group_row(d, &all, "total"))
    }
}

/// A row of `--summary`: its group, its totals, and `row` (`group`, `orphans`, `total`).
fn group_row(mut d: Map<String, Value>, t: &Total, row: &str) -> Row {
    t.fields(&mut d);
    d.insert("row".into(), Value::from(row));
    let label = match row {
        "group" => {
            d.iter().find(|(k, _)| *k == "chat").or_else(|| d.iter().next()).map(|(_, v)| plain(v)).unwrap_or_default()
        }
        other => other.to_string(),
    };
    let text = format!(
        "{:>6} files  {:>12} bytes  {:>6} found  {:>12} on disk  {:>6} thumbnails  {:>6} missing  {label}",
        t.files,
        t.bytes,
        t.found,
        t.disk.values().sum::<u64>(),
        t.thumbnails,
        t.missing
    );
    Row { json: d, text }
}

/// Copies of files as DIR/YYYY-MM/<time>_<sender>.<ext> (without a chat in DIR/<chat id>/); a file copied by
/// an earlier run is reused, another file of the same name gets `_N`.
struct Copier {
    dir: PathBuf,
    per_chat: bool,
    fresh: usize,
    already: usize,
}

impl Copier {
    /// `profile`: the Viber profile, which DIR must not be in (FR-012).
    fn new(dir: &str, profile: Option<&Path>, per_chat: bool) -> Result<Copier> {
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
    fn copy(&mut self, m: &Message, path: &str, state: State) -> Result<String> {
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
    use crate::history::fixtures::make_db;
    use crate::out::{Format, captured};
    use serde_json::json;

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
