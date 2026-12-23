//! `viberdb backup DIR` (spec 002): one backup copy in DIR, brought up to the profile on every run, and
//! `backup --check [--repair] DIR`.
//!
//! A run: lock DIR, sync the cache of every account (a key that does not fit changes nothing), plan what
//! to write (a history whose profile changed, files not yet in the copy), check the free space, write the
//! files and the new histories under new names, then commit by replacing the manifest in one rename and
//! remove the histories of the previous generation (research R1, R8). An interrupted run leaves the
//! previous copy whole; what it wrote is extra and goes with the next run or `--repair`.

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use std::collections::HashSet;

use crate::data::{Attachments, Data, Message, Query, field, file_size, has_file, message_key};
use crate::db;
use crate::decrypt::{Decrypted, decrypt_in};
use crate::error::{IoContext, Result, fail};
use crate::history;
use crate::manifest::{self, AccountEntry, FileEntry, Kept, Manifest};
use crate::out::truthy;
use crate::paths::{self, abspath, extension, show};
use crate::platform;
use crate::profile::{Account, Profile};

/// Room kept free on top of what a run writes.
const SPARE_BYTES: u64 = 1 << 20;

/// What `backup` is asked to do.
pub struct Options<'a> {
    pub dir: &'a Path,
    pub no_files: bool,
    pub force: bool,
    pub account: Option<&'a str>,
    pub key: Option<&'a str>,
    pub refresh: bool,
    /// the cache directory of viberdb
    pub cache_dir: PathBuf,
}

/// The summary of a run: a record per account; `failed` when a part could not be done (exit code 1).
pub struct Outcome {
    pub rows: Vec<Map<String, Value>>,
    pub failed: bool,
}

/// Local time as the manifest shows it.
fn now_local() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// DIR checked (spec FR-012): it exists, is not inside the profile, and is a backup directory, empty, or
/// taken over with `force`. Returns it absolute.
pub fn check_dir(profile_path: &Path, dir: &Path, force: bool) -> Result<PathBuf> {
    let dir = abspath(dir);
    if !dir.is_dir() {
        return fail(format!(
            "{} does not exist or is not a directory; create it first (viberdb does not, so that a disk that \
             is not mounted is noticed)",
            dir.display()
        ));
    }
    let real = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    let real_profile = fs::canonicalize(profile_path).unwrap_or_else(|_| profile_path.to_path_buf());
    if real.starts_with(&real_profile) {
        return fail(format!(
            "{} is inside the Viber profile {}: viberdb never writes there; choose another directory",
            dir.display(),
            profile_path.display()
        ));
    }
    if !manifest::exists(&dir) && !force {
        let others = fs::read_dir(&dir).at(&dir)?.flatten().any(|e| e.file_name() != manifest::LOCK);
        if others {
            return fail(format!(
                "{} is not empty and is not a viberdb backup; pass --force to make it one (its other files are \
                 left alone)",
                dir.display()
            ));
        }
    }
    Ok(dir)
}

/// The lock of DIR: one run at a time (FR-011); held while the returned file is open.
pub fn lock(dir: &Path) -> Result<File> {
    let p = dir.join(manifest::LOCK);
    let f = File::options().create(true).truncate(false).write(true).open(&p).at(&p)?;
    paths::chmod(&p, 0o600).at(&p)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(TryLockError::WouldBlock) => {
            fail(format!("another viberdb is working on the backup in {}; nothing was changed", dir.display()))
        }
        Err(TryLockError::Error(e)) => Err(e).at(&p),
    }
}

/// The accounts to back up: `--account`, else every account of the profile with a viber.db.
fn accounts(profile: &Profile, wanted: Option<&str>) -> Result<Vec<Account>> {
    if wanted.is_some_and(|w| !w.is_empty()) {
        return Ok(vec![profile.account(wanted)?]);
    }
    let all: Vec<Account> = profile.accounts()?.into_iter().filter(|a| a.has_db).collect();
    if all.is_empty() {
        return fail(format!("no account with viber.db in {}", profile.path.display()));
    }
    Ok(all)
}

/// What a run does for one account.
struct Plan<'a> {
    acc: &'a Account,
    d: &'a Decrypted,
    entry: AccountEntry,
    /// the history is built again: the fingerprint of the profile it will come from
    rebuild: Option<String>,
    /// files to copy into the copy
    copies: Vec<Copy>,
    /// files of messages neither in the copy nor on the machine
    missing: i64,
    /// the schema of the profile
    schema: Option<i64>,
    /// the profile is in a schema newer than viberdb knows: its history is only kept aside (FR-026)
    unsupported: bool,
}

/// A file to copy: from the machine to `entry.path` (size and md5 are filled in by the copy).
struct Copy {
    from: PathBuf,
    entry: FileEntry,
}

/// The size of a file, 0 when it is not there.
fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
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
    let ts = m.get("ts").and_then(Value::as_i64).unwrap_or(0);
    let t = chrono::DateTime::from_timestamp_millis(ts).unwrap_or_default();
    let source = show(from);
    let ext = match extension(&source) {
        "" => extension(field(m, "file_name")),
        e => e,
    };
    format!(
        "files/{}/{}_{key}{}{ext}",
        t.format("%Y-%m"),
        t.format("%Y%m%d-%H%M%S"),
        if thumbnail { "_thumb" } else { "" }
    )
}

/// A plan entry of a file found on the machine.
fn copy_of(id: &str, from: PathBuf, rel: String, kind: &str, key: &str, token: Value, name: String) -> Copy {
    let (size, mtime) = stamp(&from).unwrap_or_default();
    let entry = FileEntry {
        path: format!("{id}/{rel}"),
        kind: kind.to_string(),
        key: key.to_string(),
        token,
        name,
        source: show(&from),
        source_size: size,
        source_mtime: mtime,
        ..FileEntry::default()
    };
    Copy { from, entry }
}

/// The files of messages to copy (research R7): each message with a file or a thumbnail that the copy
/// does not have yet. Messages whose file is in the copy are not looked up at all.
fn plan_message_files(profile: &Profile, acc: &Account, data: &Data, entry: &AccountEntry) -> Result<(Vec<Copy>, i64)> {
    let have: HashSet<(&str, &str)> = entry.files.iter().map(|f| (f.key.as_str(), f.kind.as_str())).collect();
    let att = Attachments::new(profile, acc);
    let (mut copies, mut missing) = (Vec::new(), 0);
    let mut planned = HashSet::new();
    data.messages(&Query::default(), |m| {
        if !has_file(&m) {
            return Ok(());
        }
        let key = message_key(&m);
        let wants_file = truthy(&m["payload_path"]) || truthy(&m["file_name"]);
        if wants_file && !have.contains(&(key.as_str(), "file")) && planned.insert((key.clone(), "file")) {
            // a file of another size than the message says is still being downloaded
            let found = att.find_file(&m).filter(|f| file_size(&m).is_none_or(|n| stamp(f).is_some_and(|s| s.0 == n)));
            match found {
                Some(from) => {
                    let rel = message_file_name(&m, &key, false, &from);
                    let name = match field(&m, "file_name") {
                        "" => from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
                        n => n.to_string(),
                    };
                    copies.push(copy_of(&acc.id, from, rel, "file", &key, m["token"].clone(), name));
                }
                None => missing += 1,
            }
        }
        if truthy(&m["thumbnail_path"])
            && !have.contains(&(key.as_str(), "thumbnail"))
            && planned.insert((key.clone(), "thumbnail"))
            && let Some(from) = att.find_thumbnail(&m)
        {
            let rel = message_file_name(&m, &key, true, &from);
            let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            copies.push(copy_of(&acc.id, from, rel, "thumbnail", &key, m["token"].clone(), name));
        }
        Ok(())
    })?;
    Ok((copies, missing))
}

/// A name from the database that may be used as a file name: no separators, not hidden.
fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

/// The avatars to copy (FR-028): `<account>/Avatars/<Contact.DownloadID>` and
/// `<account>/Icons/<ChatInfo.IconID>.jpg` of the contacts and chats of the profile, when the copy does
/// not have that file in that state (size and mtime) yet.
fn plan_avatars(acc: &Account, data: &Data, entry: &AccountEntry) -> Result<Vec<Copy>> {
    let mut out = Vec::new();
    let sources = [
        ("contact", "Contact", "ContactID", "DownloadID", acc.dir.join("Avatars"), ""),
        ("chat", "ChatInfo", "ChatID", "IconID", acc.dir.join("Icons"), ".jpg"),
    ];
    for (what, table, id_col, name_col, folder, suffix) in sources {
        let cols: Vec<String> = {
            let mut st = data.con.prepare(&format!("pragma table_info({table})"))?;
            st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?
        };
        if !cols.iter().any(|c| c == name_col) {
            continue;
        }
        let mut st = data.con.prepare(&format!(
            "select {id_col}, {name_col} from {table} where coalesce({name_col}, '') <> '' order by {id_col}"
        ))?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(id), name) = (db::json(r.get_ref(0)?).as_i64(), db::text(r.get_ref(1)?)) else { continue };
            if !safe_name(&name) {
                continue;
            }
            let file = format!("{name}{suffix}");
            let from = folder.join(&file);
            let Some((size, mtime)) = stamp(&from) else { continue };
            let key = format!("{what}-{id}");
            let mine: Vec<&FileEntry> = entry.files.iter().filter(|f| f.kind == "avatar" && f.key == key).collect();
            if mine.iter().any(|f| f.name == file && f.source_size == size && f.source_mtime == mtime) {
                continue;
            }
            let ext = match extension(&file) {
                "" => ".jpg",
                e => e,
            };
            let rel = format!("avatars/{key}-{}{ext}", mine.len() + 1);
            out.push(copy_of(&acc.id, from, rel, "avatar", &key, Value::Null, file));
        }
    }
    Ok(out)
}

/// Copies a file into the copy through a new private file renamed at the end; returns its size and md5.
fn copy_file(from: &Path, to: &Path) -> Result<(u64, String)> {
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
    crate::cache::persist(tmp.into_temp_path(), to)?;
    Ok((size, crate::keys::hex(&h.finalize())))
}

/// Copies the planned files; a source that went away meanwhile counts as missing.
fn write_files(dir: &Path, p: &mut Plan<'_>, done: &mut Done) -> Result<()> {
    let added = now_local();
    for c in std::mem::take(&mut p.copies) {
        let to = manifest::path_in(dir, &c.entry.path);
        match copy_file(&c.from, &to) {
            Ok((size, md5)) => {
                done.files += 1;
                done.bytes += size;
                p.entry.files.push(FileEntry { size, md5, added: added.clone(), ..c.entry });
            }
            Err(crate::error::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound && !c.from.exists() => {
                if c.entry.kind == "file" {
                    done.missing += 1;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn plan<'a>(
    dir: &Path,
    m: &Manifest,
    profile: &Profile,
    acc: &'a Account,
    d: &'a Decrypted,
    no_files: bool,
) -> Result<Plan<'a>> {
    let mut entry = m.account(&acc.id).cloned().unwrap_or_else(|| AccountEntry::new(&acc.id));
    entry.nick = acc.nick.clone();
    entry.default = acc.default;
    entry.in_profile = true;
    let fingerprint = crate::cache::fingerprint(&d.cache)?;
    let schema = history::describe(&d.cache.db)?.0;
    let newest = history::KNOWN_SCHEMAS.iter().max().copied().unwrap_or(0);
    if schema.is_some_and(|s| s > newest) {
        let saved = entry.unsupported.iter().any(|k| k.fingerprint == fingerprint);
        let rebuild = (!saved).then_some(fingerprint);
        return Ok(Plan { acc, d, entry, rebuild, copies: Vec::new(), missing: 0, schema, unsupported: true });
    }
    if schema.is_some_and(|s| !history::KNOWN_SCHEMAS.contains(&s)) {
        return fail(format!(
            "account {}: the database has schema {}, which viberdb does not support",
            acc.id,
            schema.unwrap_or_default()
        ));
    }
    let have_history = !entry.history.is_empty() && manifest::path_in(dir, &entry.history).is_file();
    let same = have_history && entry.fingerprint == fingerprint && entry.history_format == history::FORMAT;
    let (mut copies, mut missing) = (Vec::new(), 0);
    if !no_files {
        let data = Data::open(&d.cache.db, Some(&acc.id))?;
        (copies, missing) = plan_message_files(profile, acc, &data, &entry)?;
        copies.extend(plan_avatars(acc, &data, &entry)?);
    }
    Ok(Plan { acc, d, entry, rebuild: (!same).then_some(fingerprint), copies, missing, schema, unsupported: false })
}

/// Fails before anything is written when DIR has not room for what the plans write (FR-013).
fn check_space(dir: &Path, plans: &[Plan<'_>]) -> Result<()> {
    let mut need = SPARE_BYTES;
    need += plans.iter().flat_map(|p| &p.copies).map(|c| c.entry.source_size).sum::<u64>();
    for p in plans.iter().filter(|p| p.rebuild.is_some()) {
        need += size_of(&p.d.cache.db);
        if !p.entry.history.is_empty() {
            // the previous history: read into the new one, maybe translated and kept aside
            need += 2 * size_of(&manifest::path_in(dir, &p.entry.history));
        }
    }
    match platform::free_space(dir) {
        Some(free) if free < need => fail(format!(
            "not enough room in {}: {free} bytes free, the backup needs about {need}; nothing was changed",
            dir.display()
        )),
        _ => Ok(()),
    }
}

/// The directory of an account in the copy, private.
fn account_dir(dir: &Path, id: &str) -> Result<PathBuf> {
    let p = dir.join(id);
    paths::create_private_dir(&p).at(&p)?;
    Ok(p)
}

/// The counts of a run for one account.
#[derive(Default)]
struct Done {
    new_messages: i64,
    files: i64,
    missing: i64,
    bytes: u64,
}

/// Builds the next generation of the history of the account under its final name (not yet in the
/// manifest); updates the entry.
fn write_history(dir: &Path, p: &mut Plan<'_>, fingerprint: &str, done: &mut Done) -> Result<()> {
    let adir = account_dir(dir, &p.acc.id)?;
    let generation = p.entry.generation + 1;
    let name = format!("history-{generation}.db");
    let part = adir.join(format!(".{name}.part"));
    crate::cache::copy_to(&p.d.cache, &part)?;
    let old = (!p.entry.history.is_empty()).then(|| manifest::path_in(dir, &p.entry.history)).filter(|h| h.is_file());
    let built = history::build(&part, old.as_deref(), &p.acc.id, chrono::Utc::now().timestamp_millis())?;
    File::open(&part).and_then(|f| f.sync_all()).at(&part)?;
    // a history that changes its schema is kept as it was (FR-025)
    if let Some(old) = &old
        && p.entry.schema_version.is_some()
        && built.schema != p.entry.schema_version
    {
        let from = p.entry.schema_version.unwrap_or_default();
        let rel = format!("{}/previous/history-{from}-{}.db", p.acc.id, chrono::Utc::now().format("%Y%m%d-%H%M%S"));
        let (size, md5) = copy_file(old, &manifest::path_in(dir, &rel))?;
        done.bytes += size;
        p.entry.schema_changes.push(Kept {
            time: now_local(),
            from: Some(from),
            to: built.schema,
            path: rel,
            size,
            md5,
            ..Kept::default()
        });
    }
    let target = adir.join(&name);
    fs::rename(&part, &target).at(&target)?;
    let e = &mut p.entry;
    e.history = format!("{}/{name}", p.acc.id);
    e.generation = generation;
    e.history_size = size_of(&target);
    e.history_md5 = crate::data::md5_file(&target).unwrap_or_default();
    e.history_format = history::FORMAT;
    e.fingerprint = fingerprint.to_string();
    e.state = p.d.report.synced.clone();
    e.viber_version = built.viber_version;
    e.schema_version = built.schema;
    e.profile_schema_version = p.schema;
    e.key_scheme = p.d.key_scheme.to_string();
    e.messages = built.messages;
    e.deleted = built.deleted;
    done.new_messages = built.new_messages;
    done.bytes += e.history_size;
    Ok(())
}

/// The history of a profile in a schema viberdb does not know, kept aside as it is (FR-026).
fn keep_unsupported(dir: &Path, p: &mut Plan<'_>, fingerprint: &str, done: &mut Done) -> Result<()> {
    let schema = p.schema.unwrap_or_default();
    let adir = account_dir(dir, &p.acc.id)?.join("unsupported");
    paths::create_private_dir(&adir).at(&adir)?;
    let name = format!("history-{schema}-{}.db", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
    let target = adir.join(&name);
    crate::cache::copy_to(&p.d.cache, &target)?;
    let size = size_of(&target);
    done.bytes += size;
    p.entry.unsupported.push(Kept {
        time: now_local(),
        from: Some(schema),
        path: format!("{}/unsupported/{name}", p.acc.id),
        size,
        md5: crate::data::md5_file(&target).unwrap_or_default(),
        fingerprint: fingerprint.to_string(),
        ..Kept::default()
    });
    Ok(())
}

/// After the commit: histories of earlier generations and leftovers of interrupted runs in the directory
/// of the account. A file another process has open (Windows) stays, as an extra file.
fn remove_old_generations(dir: &Path, entry: &AccountEntry) {
    let adir = dir.join(&entry.id);
    let current = entry.history.rsplit('/').next().unwrap_or_default().to_string();
    let Ok(list) = fs::read_dir(&adir) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let history = name.starts_with("history-") && name.ends_with(".db") && name != current;
        let leftover = name.starts_with(".history-") || name.starts_with(".viberdb-") || name.ends_with("-journal");
        if history || leftover {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn summary(dir: &Path, p: &Plan<'_>, done: &Done) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("account".into(), p.acc.id.clone().into());
    r.insert("path".into(), show(&manifest::path_in(dir, &p.entry.history)).into());
    r.insert("state".into(), p.d.report.synced.clone().into());
    r.insert("messages".into(), p.entry.messages.into());
    r.insert("new_messages".into(), done.new_messages.into());
    r.insert("files".into(), done.files.into());
    r.insert("missing_files".into(), done.missing.into());
    r.insert("deleted".into(), p.entry.deleted.into());
    r.insert("bytes".into(), done.bytes.into());
    r
}

/// `backup DIR`.
pub fn run(profile: &Profile, o: &Options<'_>) -> Result<Outcome> {
    let dir = check_dir(&profile.path, o.dir, o.force)?;
    let _lock = lock(&dir)?;
    let before = if manifest::exists(&dir) { Some(manifest::load(&dir)?) } else { None };
    let accs = accounts(profile, o.account)?;
    // every cache first: a key that does not fit or a profile without accounts changes nothing
    let mut caches = Vec::new();
    for acc in &accs {
        caches.push(decrypt_in(&o.cache_dir, profile, acc, o.key, o.refresh)?);
    }
    let mut m = before.clone().unwrap_or_else(|| Manifest {
        format: manifest::FORMAT,
        created: now_local(),
        ..Manifest::default()
    });
    if before.is_none() {
        // the mark of a backup directory comes first: an interrupted first run leaves a backup directory
        if let Err(e) = paths::chmod(&dir, 0o700) {
            crate::note!("viberdb: could not make {} private: {e}", dir.display());
        }
        manifest::save(&dir, &m)?;
    }
    let mut plans = Vec::new();
    for (acc, d) in accs.iter().zip(&caches) {
        plans.push(plan(&dir, &m, profile, acc, d, o.no_files)?);
    }
    check_space(&dir, &plans)?;
    let mut rows = Vec::new();
    let mut dones = Vec::new();
    let mut failed = false;
    for p in &mut plans {
        let mut done = Done { missing: p.missing, ..Done::default() };
        if p.unsupported {
            if let Some(fp) = p.rebuild.clone() {
                keep_unsupported(&dir, p, &fp, &mut done)?;
            }
            crate::note!(
                "viberdb: account {}: the database has schema {}, newer than this viberdb knows; the history of \
                 the profile is kept aside in the backup, the history of the copy is not changed; run `viberdb upgrade`",
                p.acc.id,
                p.schema.unwrap_or_default()
            );
            failed = true;
            dones.push(done);
            continue;
        }
        write_files(&dir, p, &mut done)?;
        if let Some(fp) = p.rebuild.clone() {
            write_history(&dir, p, &fp, &mut done)?;
        }
        dones.push(done);
    }
    // accounts that left the profile stay as they are (FR-027)
    if o.account.is_none_or(str::is_empty) {
        for a in &mut m.accounts {
            if !accs.iter().any(|acc| acc.id == a.id) {
                a.in_profile = false;
            }
        }
    }
    for p in &plans {
        match m.accounts.iter_mut().find(|a| a.id == p.entry.id) {
            Some(a) => *a = p.entry.clone(),
            None => m.accounts.push(p.entry.clone()),
        }
    }
    let changed = before.as_ref().is_none_or(|b| b.accounts != m.accounts);
    if changed {
        m.viberdb = crate::setup::VERSION.to_string();
        m.updated = now_local();
        m.machine = platform::hostname();
        m.platform = platform::name();
        manifest::save(&dir, &m)?;
        for p in &plans {
            remove_old_generations(&dir, &p.entry);
        }
    }
    manifest::write_readme(&dir)?;
    for (p, done) in plans.iter().zip(&dones) {
        rows.push(summary(&dir, p, done));
    }
    Ok(Outcome { rows, failed })
}

/// An account of the manifest for `info --backup` (spec FR-031): no files, no fingerprint.
pub fn account_info(a: &AccountEntry) -> Value {
    let changes: Vec<Value> = a
        .schema_changes
        .iter()
        .map(|k| serde_json::json!({"time": k.time, "from": k.from, "to": k.to, "previous": k.path}))
        .collect();
    serde_json::json!({
        "id": a.id, "nick": a.nick, "default": a.default, "in_profile": a.in_profile, "history": a.history,
        "state": a.state, "viber_version": a.viber_version, "schema_version": a.schema_version,
        "key_scheme": a.key_scheme, "messages": a.messages, "deleted": a.deleted, "files": a.files.len(),
        "schema_changes": changes,
    })
}

/// A summary record of `backup` as a line of text.
pub fn row_text(r: &Map<String, Value>) -> String {
    let f = |k: &str| crate::out::plain(r.get(k).unwrap_or(&Value::Null));
    if r.contains_key("problems") {
        return format!(
            "{}: {} files, {} problems, {} removed, {} restored",
            f("account"),
            f("files"),
            f("problems"),
            f("removed"),
            f("restored")
        );
    }
    format!(
        "{}: {} messages ({} new, {} deleted in Viber), {} files copied, {} missing, {} bytes written; {}",
        f("account"),
        f("messages"),
        f("new_messages"),
        f("deleted"),
        f("files"),
        f("missing_files"),
        f("bytes"),
        f("path")
    )
}

/// Every file under `dir` (hidden ones too), as paths relative to `base` with /.
fn files_under(base: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(list) = fs::read_dir(dir) else { return };
    for e in list.flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            files_under(base, &p, out);
        } else if let Ok(rel) = p.strip_prefix(base) {
            let parts: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
            out.push(parts.join("/"));
        }
    }
}

/// What is wrong with a file of the copy: missing, another size or md5; None when it is whole.
fn file_problem(path: &Path, size: u64, md5: &str) -> Option<&'static str> {
    match fs::metadata(path) {
        Err(_) => Some("missing"),
        Ok(m) if !m.is_file() => Some("missing"),
        Ok(m) if m.len() != size => Some("size differs from the manifest"),
        Ok(_) if crate::data::md5_file(path).as_deref() != Some(md5) => Some("md5 differs from the manifest"),
        Ok(_) => None,
    }
}

/// Whether SQLite finds the history sound.
fn history_sound(path: &Path) -> bool {
    let ok = db::open_ro(path).and_then(|c| Ok(c.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))?));
    ok.is_ok_and(|s| s == "ok")
}

/// `backup --check [--repair] DIR` (FR-019, research R9): the histories, the files of the manifest and
/// the files that are not in it. Problems go to stderr as paths inside the copy, without any text of
/// the history.
pub fn check(dir: &Path, repair: bool) -> Result<Outcome> {
    let dir = abspath(dir);
    let m = manifest::load(&dir)?;
    let _lock = lock(&dir)?;
    let mut rows = Vec::new();
    let mut failed = false;
    let say = |rel: &str, what: &str| crate::note!("{rel}: {what}");
    // temporary files of an interrupted run at the top of DIR (other files there are not ours)
    for e in fs::read_dir(&dir).at(&dir)?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(".viberdb-") && name.ends_with(".part") {
            if repair && fs::remove_file(e.path()).is_ok() {
                say(&name, "extra, removed");
            } else {
                say(&name, "extra (not in the manifest)");
                failed = true;
            }
        }
    }
    for a in &m.accounts {
        let (mut problems, mut removed, mut restored) = (0, 0, 0);
        if !a.history.is_empty() {
            let path = manifest::path_in(&dir, &a.history);
            let what = file_problem(&path, a.history_size, &a.history_md5)
                .or_else(|| (!history_sound(&path)).then_some("damaged (SQLite integrity check)"));
            if let Some(what) = what {
                say(&a.history, what);
                problems += 1;
            }
        }
        for k in a.schema_changes.iter().chain(&a.unsupported) {
            if let Some(what) = file_problem(&manifest::path_in(&dir, &k.path), k.size, &k.md5) {
                say(&k.path, what);
                problems += 1;
            }
        }
        for f in &a.files {
            let path = manifest::path_in(&dir, &f.path);
            let Some(what) = file_problem(&path, f.size, &f.md5) else { continue };
            let source = Path::new(&f.source);
            let again = repair
                && file_problem(source, f.size, &f.md5).is_none()
                && copy_file(source, &path).is_ok_and(|(size, md5)| size == f.size && md5 == f.md5);
            if again {
                say(&f.path, &format!("{what}, restored from the machine"));
                restored += 1;
            } else {
                say(&f.path, what);
                problems += 1;
            }
        }
        let known: HashSet<&str> = a.known_paths().into_iter().collect();
        let mut present = Vec::new();
        files_under(&dir, &dir.join(&a.id), &mut present);
        present.sort();
        for rel in present.iter().filter(|r| !known.contains(r.as_str())) {
            if repair && fs::remove_file(manifest::path_in(&dir, rel)).is_ok() {
                say(rel, "extra, removed");
                removed += 1;
            } else {
                say(rel, "extra (not in the manifest)");
                problems += 1;
            }
        }
        failed |= problems > 0;
        let mut r = Map::new();
        r.insert("account".into(), a.id.clone().into());
        r.insert("files".into(), a.files.len().into());
        r.insert("problems".into(), problems.into());
        r.insert("removed".into(), removed.into());
        r.insert("restored".into(), restored.into());
        rows.push(r);
    }
    Ok(Outcome { rows, failed })
}
