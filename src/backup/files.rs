//! Files of a backup copy (spec 002 FR-005, FR-007, FR-020, FR-028, research R7): files and thumbnails of
//! messages, avatars of contacts and chats; each is copied once, under a name without data of the chat.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::manifest::{AccountEntry, FileEntry};
use crate::base::error::{IoContext, Result};
use crate::base::hash;
use crate::base::json::truthy;
use crate::base::paths::{self, extension, show};
use crate::base::sqlite;
use crate::history::{Attachments, Data, Message, Query, text_of};
use crate::store::profile::{Account, Profile};

/// A file to copy: from the machine to `entry.path` (size and md5 are filled in by the copy).
pub(super) struct Copy {
    pub from: PathBuf,
    pub entry: FileEntry,
}

/// Size and mtime (ns) of a file, None when it is not a file.
fn stamp(p: &Path) -> Option<(u64, i64)> {
    let m = fs::metadata(p).ok().filter(fs::Metadata::is_file)?;
    let ns = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
    Some((m.len(), ns))
}

/// The name of a file of a message in the copy (FR-020): the month and time of the message in UTC and
/// its key, with a safe extension of the source file or of the original name; never other data of the
/// conversation, and the same on every run.
fn message_file_name(m: &Message, key: &str, thumbnail: bool, from: &Path) -> String {
    let ts = m.ts_ms();
    let t = chrono::DateTime::from_timestamp_millis(ts).unwrap_or_default();
    let source = show(from);
    let ext = match extension(&source) {
        "" => extension(text_of(&m.file_name)),
        e => e,
    };
    format!(
        "files/{}/{}_{key}{}{ext}",
        t.format("%Y-%m"),
        t.format("%Y%m%d-%H%M%S"),
        if thumbnail { "_thumb" } else { "" }
    )
}

/// What a file of the copy belongs to: the account, the key of its message (or avatar) and the token.
struct Owner<'a> {
    id: &'a str,
    key: &'a str,
    token: Value,
}

/// A plan entry of a file found on the machine.
fn copy_of(owner: &Owner<'_>, from: PathBuf, rel: &str, kind: &str, name: String) -> Copy {
    let (size, mtime) = stamp(&from).unwrap_or_default();
    let entry = FileEntry {
        path: format!("{}/{rel}", owner.id),
        kind: kind.to_string(),
        key: owner.key.to_string(),
        token: owner.token.clone(),
        name,
        source: show(&from),
        source_size: size,
        source_mtime: mtime,
        ..FileEntry::default()
    };
    Copy { from, entry }
}

/// The keys of files the copy has, and of those `forget --files-only` removed (spec 021 FR-011), which are
/// never copied again.
fn had(entry: &AccountEntry) -> HashSet<(&str, &str)> {
    let mut have: HashSet<(&str, &str)> = entry.files.iter().map(|f| (f.key.as_str(), f.kind.as_str())).collect();
    have.extend(entry.dropped_files.iter().filter_map(|k| k.rsplit_once('|')));
    have
}

/// The files of messages to copy (research R7): each message with a file or a thumbnail that the copy
/// does not have yet, but in the chats of `skip` (spec 021). Messages whose file is in the copy are not looked
/// up at all.
pub(super) fn plan_message_files(
    profile: &Profile,
    acc: &Account,
    data: &Data,
    entry: &AccountEntry,
    skip: &HashSet<i64>,
) -> Result<(Vec<Copy>, HashSet<String>)> {
    let have = had(entry);
    let att = Attachments::with_dirs(profile.downloads_dirs(), acc.dir.join("Thumbnails"));
    let (mut copies, mut missing) = (Vec::new(), HashSet::new());
    let mut planned = HashSet::new();
    data.messages(&Query::default(), |m| {
        if !m.has_file() || m.chat_id.as_i64().is_some_and(|c| skip.contains(&c)) {
            return Ok(());
        }
        let key = m.key();
        let owner = Owner { id: &acc.id, key: &key, token: m.token.clone() };
        let wants_file = truthy(&m.payload_path) || truthy(&m.file_name);
        if wants_file && !have.contains(&(key.as_str(), "file")) && planned.insert((key.clone(), "file")) {
            // a file of another size than the message says is still being downloaded
            let found = att.find_file(&m).filter(|f| m.file_bytes().is_none_or(|n| stamp(f).is_some_and(|s| s.0 == n)));
            match found {
                Some(from) => {
                    let rel = message_file_name(&m, &key, false, &from);
                    let name = match text_of(&m.file_name) {
                        "" => from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        n => n.to_string(),
                    };
                    copies.push(copy_of(&owner, from, &rel, "file", name));
                }
                None => {
                    missing.insert(key.clone());
                }
            }
        }
        if truthy(&m.thumbnail_path)
            && !have.contains(&(key.as_str(), "thumbnail"))
            && planned.insert((key.clone(), "thumbnail"))
            && let Some(from) = att.find_thumbnail(&m)
        {
            let rel = message_file_name(&m, &key, true, &from);
            let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            copies.push(copy_of(&owner, from, &rel, "thumbnail", name));
        }
        Ok(())
    })?;
    Ok((copies, missing))
}

/// The files and thumbnails of messages that the backup copies among the added sources have and this copy
/// lacks (spec 004 FR-011): the same relative name (it holds only the time and the key of the message), so a
/// file is stored once. Avatars are named by the ids of one machine and are left (T015).
pub(super) fn plan_source_files(dirs: &[&Path], id: &str, entry: &AccountEntry, planned: &[Copy]) -> Result<Vec<Copy>> {
    let mut have: HashSet<(String, String)> =
        had(entry).into_iter().map(|(k, kind)| (k.to_string(), kind.to_string())).collect();
    have.extend(planned.iter().map(|c| (c.entry.key.clone(), c.entry.kind.clone())));
    let mut out = Vec::new();
    for dir in dirs {
        let m = super::manifest::load(dir)?;
        let Some(theirs) = m.account(id) else { continue };
        for f in theirs.files.iter().filter(|f| f.kind == "file" || f.kind == "thumbnail") {
            let from = super::manifest::path_in(dir, &f.path);
            if !safe_relative(&f.path) || have.contains(&(f.key.clone(), f.kind.clone())) {
                continue;
            }
            let Some((size, mtime)) = stamp(&from) else { continue };
            have.insert((f.key.clone(), f.kind.clone()));
            let entry = FileEntry {
                source: show(&from),
                source_size: size,
                source_mtime: mtime,
                size: 0,
                md5: String::new(),
                added: String::new(),
                ..f.clone()
            };
            out.push(Copy { from, entry });
        }
    }
    Ok(out)
}

/// The files and thumbnails of messages that the profile copies among the added sources have (`sources`: the
/// directory of each and the synced cache of the account `id` there) and neither this copy nor `planned`
/// has (spec 004 FR-011): found by the rules of `attachments` in the downloads and thumbnails of that copy,
/// stored under the name the message gives, so a file is stored once.
pub(super) fn plan_profile_source_files(
    sources: &[(&Path, &Path)],
    id: &str,
    entry: &AccountEntry,
    planned: &[&Copy],
) -> Result<Vec<Copy>> {
    let mut have: HashSet<(String, String)> =
        planned.iter().map(|c| (c.entry.key.clone(), c.entry.kind.clone())).collect();
    let mut out = Vec::new();
    for (dir, cache) in sources {
        let profile = Profile::unchecked(Some(&dir.to_string_lossy()), None, None, None);
        let Some(acc) = profile.accounts()?.into_iter().find(|a| a.id == id) else { continue };
        let data = Data::open(cache, Some(id))?;
        let (copies, _) = plan_message_files(&profile, &acc, &data, entry, &HashSet::new())?;
        for c in copies {
            if have.insert((c.entry.key.clone(), c.entry.kind.clone())) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

/// A path of a manifest that stays inside the copy: relative, without `..`.
pub(super) fn safe_relative(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.contains('\\') && !p.split('/').any(|c| c == ".." || c.contains(':'))
}

/// A name from the database that may be used as a file name: no separators, not hidden.
fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// The avatars to copy (FR-028): `<account>/Avatars/<Contact.DownloadID>` and
/// `<account>/Icons/<ChatInfo.IconID>.jpg` of the contacts and chats of the profile, when the copy does
/// not have that file in that state (size and mtime) yet.
pub(super) fn plan_avatars(acc: &Account, data: &Data, entry: &AccountEntry, skip: &HashSet<i64>) -> Result<Vec<Copy>> {
    let (avatars, icons) = (acc.dir.join("Avatars"), acc.dir.join("Icons"));
    let find = |what: &str, file: &str| Some(if what == "contact" { avatars.join(file) } else { icons.join(file) });
    plan_avatars_in(&acc.id, data, entry, (None, skip), &find)
}

/// The avatars of the contacts and chats of the profile that the copy and `planned` lack and an added source
/// has (004 FR-025): a profile copy in its `Avatars` and `Icons`, a backup copy among its stored avatars by
/// the original name. The name is the id Viber downloaded the picture by, the same on every machine.
pub(super) fn plan_source_avatars(
    id: &str,
    data: &Data,
    entry: &AccountEntry,
    planned: &[&Copy],
    (copies, profiles, skip): (&[&Path], &[(&Path, &Path)], &HashSet<i64>),
) -> Result<Vec<Copy>> {
    let mut stored: std::collections::HashMap<(String, String), PathBuf> = std::collections::HashMap::new();
    for dir in copies {
        let m = super::manifest::load(dir)?;
        let Some(theirs) = m.account(id) else { continue };
        for f in theirs.files.iter().filter(|f| f.kind == "avatar" && safe_relative(&f.path)) {
            let what = f.key.split('-').next().unwrap_or_default().to_string();
            stored.entry((what, f.name.clone())).or_insert_with(|| super::manifest::path_in(dir, &f.path));
        }
    }
    let find = |what: &str, file: &str| {
        let in_profiles = profiles.iter().map(|(dir, _)| {
            let acc = dir.join(id);
            if what == "contact" { acc.join("Avatars").join(file) } else { acc.join("Icons").join(file) }
        });
        in_profiles.chain(stored.get(&(what.to_string(), file.to_string())).cloned()).find(|p| p.is_file())
    };
    let keys: HashSet<&str> =
        planned.iter().filter(|c| c.entry.kind == "avatar").map(|c| c.entry.key.as_str()).collect();
    plan_avatars_in(id, data, entry, (Some(&keys), skip), &find)
}

/// The avatars of the contacts and chats of `data` found by `find` (what, file name); `planned`: from an
/// added source, the keys already planned (a file of a source is taken once, whatever its state); no icon of
/// a chat of `skip` (spec 021).
fn plan_avatars_in(
    id: &str,
    data: &Data,
    entry: &AccountEntry,
    (planned, skip): (Option<&HashSet<&str>>, &HashSet<i64>),
    find: &dyn Fn(&str, &str) -> Option<PathBuf>,
) -> Result<Vec<Copy>> {
    let mut out = Vec::new();
    let [contacts, chats] = crate::viber::sql::AVATARS;
    for ((what, table, id_col, name_col), suffix) in [(contacts, ""), (chats, ".jpg")] {
        if !crate::viber::schema::has_column(&data.con, "main", table, name_col)? {
            continue;
        }
        let mut st = data.con.prepare(&format!(
            "select {id_col}, {name_col} from {table} where coalesce({name_col}, '') <> '' order by {id_col}"
        ))?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(row_id), name) = (sqlite::json(r.get_ref(0)?).as_i64(), sqlite::text(r.get_ref(1)?)) else {
                continue;
            };
            if !safe_name(&name) || (what != "contact" && skip.contains(&row_id)) {
                continue;
            }
            let file = format!("{name}{suffix}");
            let key = format!("{what}-{row_id}");
            if planned.is_some_and(|p| p.contains(key.as_str())) {
                continue;
            }
            let Some(from) = find(what, &file) else { continue };
            let Some((size, mtime)) = stamp(&from) else { continue };
            let mine: Vec<&FileEntry> = entry.files.iter().filter(|f| f.kind == "avatar" && f.key == key).collect();
            let same = |f: &&FileEntry| {
                f.name == file && (planned.is_some() || (f.source_size == size && f.source_mtime == mtime))
            };
            // the same picture downloaded again: only the time of the file is another one
            let again = |f: &&FileEntry| {
                f.name == file
                    && f.source_size == size
                    && !f.md5.is_empty()
                    && hash::md5_file(&from).as_ref() == Some(&f.md5)
            };
            if mine.iter().any(same) || mine.iter().any(again) {
                continue;
            }
            let ext = match extension(&file) {
                "" => ".jpg",
                e => e,
            };
            let rel = format!("avatars/{key}-{}{ext}", mine.len() + 1);
            out.push(copy_of(&Owner { id, key: &key, token: Value::Null }, from, &rel, "avatar", file));
        }
    }
    Ok(out)
}

/// What became of a file to copy.
pub(super) enum Copied {
    /// its size and md5
    Done(u64, String),
    /// it went away meanwhile
    Gone,
    /// it is there and cannot be read: why
    Unreadable(String),
}

/// Copies a file into the copy. One file that cannot be read (its permissions, a bad sector) does not stop the
/// run; a failure to write into the copy does.
pub(super) fn copy_in(from: &Path, to: &Path) -> Result<Copied> {
    let e = match copy_file(from, to) {
        Ok((size, md5)) => return Ok(Copied::Done(size, md5)),
        Err(e) => e,
    };
    if !from.exists() {
        return Ok(Copied::Gone);
    }
    // whose failure it was: the file read alone
    match File::open(from).and_then(|mut f| std::io::copy(&mut f, &mut std::io::sink())) {
        Err(why) => Ok(Copied::Unreadable(why.to_string())),
        Ok(_) => Err(e),
    }
}

/// Copies a file into the copy through a new private file renamed at the end; returns its size and md5.
pub(super) fn copy_file(from: &Path, to: &Path) -> Result<(u64, String)> {
    use md5::{Digest, Md5};
    use std::io::{Read, Write};
    let parent = to.parent().unwrap_or(Path::new("."));
    paths::create_private_dir(parent).at(parent)?;
    let mut src = File::open(from).at(from)?;
    let mut tmp = tempfile::Builder::new().prefix(".viberdb-").suffix(".part").tempfile_in(parent).at(parent)?;
    paths::chmod(tmp.path(), 0o600).at(tmp.path())?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = src.read(&mut buf).at(from)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        tmp.write_all(&buf[..n]).at(tmp.path())?;
        size += n as u64;
    }
    tmp.as_file().sync_all().at(tmp.path())?;
    crate::store::cache::persist(tmp.into_temp_path(), to)?;
    Ok((size, crate::base::hash::hex(&h.finalize())))
}
