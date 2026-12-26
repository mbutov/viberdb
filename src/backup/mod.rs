//! `viberdb backup DIR` (spec 002): one backup copy in DIR, brought up to the profile on every run, and
//! `backup --check [--repair] DIR`.
//!
//! A run: lock DIR, sync the cache of every account (a key that does not fit changes nothing), plan what
//! to write (a history whose profile changed, files not yet in the copy), check the free space, write the
//! files and the new histories under new names, then commit by replacing the manifest in one rename and
//! remove the histories of the previous generation (research R1, R8). An interrupted run leaves the
//! previous copy whole; what it wrote is extra and goes with the next run or `--repair`.

pub mod check;
mod files;
pub mod filter;
pub mod forget;
pub mod history;
pub mod manifest;
mod only_sources;

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use self::files::{
    Copy, copy_file, plan_avatars, plan_message_files, plan_profile_source_files, plan_source_avatars,
    plan_source_files,
};
use self::manifest::{AccountEntry, FileEntry, Kept, Manifest};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, abspath, show};
use crate::base::platform;
use crate::history::Data;
use crate::store::decrypt::{Decrypted, decrypt_in};
use crate::store::profile::{Account, Profile};
pub use check::check;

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
    /// sources to merge in (`--add`, spec 004)
    pub add: &'a [Source],
    /// what the owner deleted: kept everywhere (`keep_own`, the default), or let go everywhere, or in the
    /// chats named (ids or names) - `[backup] keep_own_deletions`, `forget_own_deletions_in` (spec 020)
    pub keep_own: bool,
    pub forget_in: &'a [String],
    /// the chats the copy keeps (spec 021): `[backup] kinds`, `include`, `exclude` or the options of the run
    pub filter: &'a filter::ChatFilter,
}

/// A source of `backup --add` (spec 004 FR-002): another backup copy, a profile copy (its directory and the
/// synced caches of its accounts) or a plain decrypted file (its account and path).
pub enum Source {
    Copy(PathBuf),
    ProfileCopy(PathBuf, Vec<(String, PathBuf)>),
    Histories(Vec<(String, PathBuf)>),
}

impl Source {
    /// The histories ready to merge by account; None for a backup copy (its manifest names them).
    fn histories(&self) -> Option<&[(String, PathBuf)]> {
        match self {
            Source::Copy(_) => None,
            Source::ProfileCopy(_, list) | Source::Histories(list) => Some(list),
        }
    }

    /// The directories of the backup copies among `add`.
    fn copies(add: &[Source]) -> Vec<&Path> {
        add.iter().filter_map(|s| if let Source::Copy(d) = s { Some(d.as_path()) } else { None }).collect()
    }

    /// The profile copies among `add` that have the account `id`: their directory and its synced cache.
    fn profiles<'a>(add: &'a [Source], id: &str) -> Vec<(&'a Path, &'a Path)> {
        add.iter()
            .filter_map(|s| match s {
                Source::ProfileCopy(dir, list) => {
                    list.iter().find(|(acc, _)| acc == id).map(|(_, cache)| (dir.as_path(), cache.as_path()))
                }
                _ => None,
            })
            .collect()
    }
}

/// The result of a run: a record per account for stdout, lines for stderr (warnings, problems of
/// `--check`), and `failed` when a part could not be done (exit code 1). The caller prints them.
pub struct Outcome {
    pub rows: Vec<Map<String, Value>>,
    pub notes: Vec<String>,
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
    /// the histories of this account in the added sources, with their fingerprints (spec 004) and the source
    /// as given to `--add` (spec 021 FR-012)
    sources: Vec<(PathBuf, String, String)>,
    /// where the deletions of the owner leave the copy (spec 020)
    forget: history::Forget,
    /// files of messages the owner deleted that leave the copy after the commit
    gone_files: Vec<String>,
    /// the chats of the profile the filter of the copy skips (spec 021)
    skip: std::collections::HashSet<i64>,
    /// the files this run copied in (paths in the copy)
    copied: std::collections::HashSet<String>,
}

/// The size of a file, 0 when it is not there.
fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map_or(0, |m| m.len())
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
                p.copied.insert(c.entry.path.clone());
                p.entry.files.push(FileEntry { size, md5, added: added.clone(), ..c.entry });
            }
            Err(crate::base::error::Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound && !c.from.exists() => {
                if c.entry.kind == "file" {
                    done.missing += 1;
                }
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Where and what a run copies.
struct Scope<'a> {
    /// DIR, absolute
    dir: &'a Path,
    profile: &'a Profile,
    no_files: bool,
    add: &'a [Source],
    keep_own: bool,
    forget_in: &'a [String],
    filter: &'a filter::ChatFilter,
}

/// The plan of a profile in a schema newer than viberdb knows: its history is only kept aside (FR-026), once
/// per state of the profile.
fn unsupported_plan<'a>(
    acc: &'a Account,
    d: &'a Decrypted,
    entry: AccountEntry,
    fingerprint: String,
    schema: Option<i64>,
) -> Plan<'a> {
    let saved = entry.unsupported.iter().any(|k| k.fingerprint == fingerprint);
    Plan {
        acc,
        d,
        entry,
        rebuild: (!saved).then_some(fingerprint),
        copies: Vec::new(),
        missing: 0,
        schema,
        unsupported: true,
        sources: Vec::new(),
        forget: history::Forget::Nothing,
        gone_files: Vec::new(),
        skip: std::collections::HashSet::new(),
        copied: std::collections::HashSet::new(),
    }
}

/// What the run does for the account `acc` whose cache is synced (`d`), by the manifest `m`.
fn plan<'a>(
    scope: &Scope<'_>,
    m: &Manifest,
    acc: &'a Account,
    d: &'a Decrypted,
    notes: &mut Vec<String>,
) -> Result<Plan<'a>> {
    let Scope { dir, profile, no_files, add, .. } = *scope;
    let mut entry = m.account(&acc.id).cloned().unwrap_or_else(|| AccountEntry::new(&acc.id));
    entry.nick = acc.nick.clone();
    entry.default = acc.default;
    entry.in_profile = true;
    let fingerprint = crate::store::cache::fingerprint(&d.cache)?;
    let schema = history::describe(&d.cache.db)?.0;
    if schema.is_some_and(|s| s > crate::viber::schema::newest()) {
        return Ok(unsupported_plan(acc, d, entry, fingerprint, schema));
    }
    if schema.is_some_and(|s| crate::viber::schema::family(s).is_none()) {
        return fail(format!(
            "account {}: the database has schema {}, which viberdb does not support",
            acc.id,
            schema.unwrap_or_default()
        ));
    }
    let have_history = !entry.history.is_empty() && manifest::path_in(dir, &entry.history).is_file();
    let sources = source_histories(add, &acc.id)?;
    let fps: Vec<String> = sources.iter().map(|(_, fp, _)| fp.clone()).collect();
    let added_before = fps.iter().all(|fp| entry.sources.contains(fp));
    let data = Data::open(&d.cache.db, Some(&acc.id))?;
    let skip = scope
        .filter
        .skipped(&data, true, |n| notes.push(format!("viberdb: account {}: backup filter: {n}", acc.id)))?;
    // a history built under another filter is built again (spec 021)
    let current = have_history
        && entry.history_format == history::FORMAT
        && added_before
        && entry.filter == scope.filter.describe();
    // other pages, the same rows: Viber writes read marks and statuses all the time (#191); the chats the
    // filter skips change nothing either (spec 021 FR-006)
    let same = current
        && (entry.fingerprint == fingerprint
            || (!entry.content.is_empty() && data.content_fingerprint_without(&skip)? == entry.content));
    let (copies, missing) =
        if no_files { (Vec::new(), 0) } else { plan_files(profile, add, (acc, d, &data), &entry, &skip)? };
    let rebuild = (!same).then_some(fingerprint);
    let forget = own_policy(scope, acc, d, notes)?;
    Ok(Plan {
        acc,
        d,
        entry,
        rebuild,
        copies,
        missing,
        schema,
        unsupported: false,
        sources,
        forget,
        gone_files: Vec::new(),
        skip,
        copied: std::collections::HashSet::new(),
    })
}

/// The files of messages neither on the machine nor in a source.
fn count_of_missing(lacking: &std::collections::HashSet<String>, from_sources: &[Copy]) -> i64 {
    let found = from_sources.iter().filter(|c| c.entry.kind == "file" && lacking.contains(&c.entry.key)).count();
    i64::try_from(lacking.len().saturating_sub(found)).unwrap_or(i64::MAX)
}

/// The files to copy for the account: of its messages and avatars on the machine, then of the source copies
/// (004 FR-011); and the files of messages neither has.
/// The chats of `skip` (spec 021) give no files, thumbnails or icons.
fn plan_files(
    profile: &Profile,
    add: &[Source],
    (acc, _d, data): (&Account, &Decrypted, &Data),
    entry: &AccountEntry,
    skip: &std::collections::HashSet<i64>,
) -> Result<(Vec<Copy>, i64)> {
    let (mut copies, lacking) = plan_message_files(profile, acc, data, entry, skip)?;
    copies.extend(plan_avatars(acc, data, entry, skip)?);
    let (dirs, profiles) = (Source::copies(add), Source::profiles(add, &acc.id));
    let mut from_sources = plan_source_files(&dirs, &acc.id, entry, &copies)?;
    let planned: Vec<&Copy> = copies.iter().chain(&from_sources).collect();
    let from_profiles = plan_profile_source_files(&profiles, &acc.id, entry, &planned)?;
    let planned: Vec<&Copy> = copies.iter().chain(&from_sources).chain(&from_profiles).collect();
    let avatars = plan_source_avatars(&acc.id, data, entry, &planned, (&dirs, &profiles, skip))?;
    from_sources.extend(from_profiles);
    from_sources.extend(avatars);
    // a file the machine lacks and a source has is not missing (004 FR-011)
    let missing = count_of_missing(&lacking, &from_sources);
    copies.extend(from_sources);
    Ok((copies, missing))
}

/// Where the deletions of the owner leave the copy for the account (spec 020): the chats of
/// `forget_own_deletions_in` by id or name on its synced cache; a name that fits no chat is a warning.
fn own_policy(scope: &Scope<'_>, acc: &Account, d: &Decrypted, notes: &mut Vec<String>) -> Result<history::Forget> {
    if !scope.keep_own {
        return Ok(history::Forget::All);
    }
    if scope.forget_in.is_empty() {
        return Ok(history::Forget::Nothing);
    }
    let data = Data::open(&d.cache.db, Some(&acc.id))?;
    let mut chats = std::collections::HashSet::new();
    for spec in scope.forget_in {
        match data.resolve_chat(spec) {
            Ok(c) => {
                chats.insert(c.id);
            }
            Err(e) => notes.push(format!("viberdb: account {}: forget_own_deletions_in: {e}", acc.id)),
        }
    }
    Ok(history::Forget::Chats(chats))
}

/// The file entries of the messages the owner deleted that left the history: out of the manifest, their
/// files removed after the commit.
fn forget_files(p: &mut Plan<'_>, dropped: &[i64]) {
    if dropped.is_empty() {
        return;
    }
    let dropped: std::collections::HashSet<i64> = dropped.iter().copied().collect();
    let (gone, kept): (Vec<FileEntry>, Vec<FileEntry>) = std::mem::take(&mut p.entry.files)
        .into_iter()
        .partition(|f| f.token.as_i64().is_some_and(|t| dropped.contains(&t)));
    p.entry.files = kept;
    p.gone_files.extend(gone.into_iter().map(|f| f.path));
}

/// The history of the account `id` in each added source (spec 004) with its fingerprint
/// `<path>|<size>|<mtime>` and the source as given (its directory or file, spec 021 FR-012); a source without
/// this account adds nothing to it.
fn source_histories(add: &[Source], id: &str) -> Result<Vec<(PathBuf, String, String)>> {
    let mut out = Vec::new();
    for src in add {
        let label = match src {
            Source::Copy(dir) | Source::ProfileCopy(dir, _) => show(dir),
            Source::Histories(list) => list.iter().find(|(acc, _)| acc == id).map(|(_, p)| show(p)).unwrap_or_default(),
        };
        let path = match src {
            Source::Copy(dir) => {
                let m = manifest::load(dir)?;
                let Some(e) = m.account(id).filter(|e| !e.history.is_empty()) else { continue };
                manifest::path_in(dir, &e.history)
            }
            other => match other.histories().and_then(|list| list.iter().find(|(acc, _)| acc == id)) {
                Some((_, p)) => p.clone(),
                None => continue,
            },
        };
        let meta = fs::metadata(&path).at(&path)?;
        let mtime =
            meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        out.push((path.clone(), format!("{}|{}|{mtime}", show(&path), meta.len()), label));
    }
    Ok(out)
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
    /// messages the added sources brought (spec 004)
    added: i64,
    files: i64,
    missing: i64,
    bytes: u64,
    /// lines for stderr: messages whose time differs between the sources (004 FR-010)
    notes: Vec<String>,
}

/// Builds the next generation of the history of the account under its final name (not yet in the
/// manifest); updates the entry.
fn write_history(
    dir: &Path,
    p: &mut Plan<'_>,
    (fingerprint, filter): (&str, &filter::ChatFilter),
    done: &mut Done,
) -> Result<()> {
    let adir = account_dir(dir, &p.acc.id)?;
    let generation = p.entry.generation + 1;
    let name = format!("history-{generation}.db");
    let part = adir.join(format!(".{name}.part"));
    crate::store::cache::copy_to(&p.d.cache, &part)?;
    // what this state of the profile shows, before the history is built on the copy
    let content = Data::open(&part, Some(&p.acc.id))?.content_fingerprint_without(&p.skip)?;
    let old = (!p.entry.history.is_empty()).then(|| manifest::path_in(dir, &p.entry.history)).filter(|h| h.is_file());
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut built = history::build_forgetting(&part, old.as_deref(), &p.acc.id, now_ms, (&p.forget, &p.skip))?;
    forget_files(p, &built.dropped);
    if let Some(added) = add_sources(&part, p, now_ms, done, filter)? {
        built.messages = added.total;
        built.schema = added.schema;
    }
    if !filter.is_default() {
        history::drop_skipped(&part, &p.skip)?;
        prune_files(p, &part, done)?;
        built.messages = history::holding(&part)?.messages;
    }
    if p.forget != history::Forget::Nothing || !p.skip.is_empty() {
        // no free page keeps a text the owner deleted (also those Viber left in its own file; spec 020 FR-003),
        // nor one of a chat the filter skips (spec 021)
        rusqlite::Connection::open(&part)?.execute_batch("VACUUM")?;
    }
    // with write access: Windows flushes only a file opened for writing
    File::options().write(true).open(&part).and_then(|f| f.sync_all()).at(&part)?;
    if let Some(old) = &old {
        done.bytes += keep_previous(dir, &mut p.entry, old, built.schema)?;
    }
    let target = adir.join(&name);
    fs::rename(&part, &target).at(&target)?;
    let e = &mut p.entry;
    e.history = format!("{}/{name}", p.acc.id);
    e.generation = generation;
    e.history_size = size_of(&target);
    e.history_md5 = crate::base::hash::md5_file(&target).unwrap_or_default();
    e.history_format = history::FORMAT;
    e.fingerprint = fingerprint.to_string();
    e.content = content;
    e.state = p.d.report.synced.clone();
    e.viber_version = built.viber_version;
    e.schema_version = built.schema;
    e.profile_schema_version = p.schema;
    e.key_scheme = p.d.key_scheme.to_string();
    e.messages = built.messages;
    e.deleted = built.deleted;
    e.filter = filter.describe();
    done.new_messages = built.new_messages;
    done.bytes += e.history_size;
    Ok(())
}

/// The files this run copied for messages the new history at `part` does not have (an added source brought
/// them for a chat the filter does not take, spec 021): out of the manifest, removed after the commit.
fn prune_files(p: &mut Plan<'_>, part: &Path, done: &mut Done) -> Result<()> {
    if p.copied.is_empty() {
        return Ok(());
    }
    let tokens = history::tokens(part)?;
    let (gone, kept): (Vec<FileEntry>, Vec<FileEntry>) =
        std::mem::take(&mut p.entry.files).into_iter().partition(|f| {
            p.copied.contains(&f.path)
                && (f.kind == "file" || f.kind == "thumbnail")
                && f.token.as_i64().is_some_and(|t| t != 0 && !tokens.contains(&t))
        });
    p.entry.files = kept;
    done.files -= i64::try_from(gone.len()).unwrap_or(0);
    p.gone_files.extend(gone.into_iter().map(|f| f.path));
    Ok(())
}

/// A history that changes its schema (to `schema`) is kept as it was (FR-025): `old`, the previous history
/// of `entry`, copied aside and written down; the bytes written.
fn keep_previous(dir: &Path, entry: &mut AccountEntry, old: &Path, schema: Option<i64>) -> Result<u64> {
    let Some(from) = entry.schema_version.filter(|_| schema != entry.schema_version) else {
        return Ok(0);
    };
    let rel = format!("{}/previous/history-{from}-{}.db", entry.id, chrono::Utc::now().format("%Y%m%d-%H%M%S"));
    let (size, md5) = copy_file(old, &manifest::path_in(dir, &rel))?;
    entry.schema_changes.push(Kept {
        time: now_local(),
        from: Some(from),
        to: schema,
        path: rel,
        size,
        md5,
        ..Kept::default()
    });
    Ok(size)
}

/// Merges the added sources (spec 004) into the history being built at `part`; what the last one left
/// (the messages and the schema of the history), None without sources.
fn add_sources(
    part: &Path,
    p: &mut Plan<'_>,
    now_ms: i64,
    done: &mut Done,
    filter: &filter::ChatFilter,
) -> Result<Option<history::Added>> {
    let mut last = None;
    for (src, fp, label) in &p.sources {
        let added = history::add_source_filtered(part, src, &p.acc.id, now_ms, (&p.skip, filter, label))?;
        done.added += added.messages;
        for (token, seconds) in &added.apart {
            done.notes.push(format!(
                "viberdb: account {}: message {token} has a time {seconds} s away in {}; the time the copy had is kept",
                p.acc.id,
                show(src)
            ));
        }
        if !p.entry.sources.contains(fp) {
            p.entry.sources.push(fp.clone());
        }
        last = Some(added);
    }
    Ok(last)
}

/// The history of a profile in a schema viberdb does not know, kept aside as it is (FR-026).
fn keep_unsupported(dir: &Path, p: &mut Plan<'_>, fingerprint: &str, done: &mut Done) -> Result<()> {
    let schema = p.schema.unwrap_or_default();
    let adir = account_dir(dir, &p.acc.id)?.join("unsupported");
    paths::create_private_dir(&adir).at(&adir)?;
    let name = format!("history-{schema}-{}.db", chrono::Utc::now().format("%Y%m%d-%H%M%S"));
    let target = adir.join(&name);
    crate::store::cache::copy_to(&p.d.cache, &target)?;
    let size = size_of(&target);
    done.bytes += size;
    p.entry.unsupported.push(Kept {
        time: now_local(),
        from: Some(schema),
        path: format!("{}/unsupported/{name}", p.acc.id),
        size,
        md5: crate::base::hash::md5_file(&target).unwrap_or_default(),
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
    r.insert("added_messages".into(), done.added.into());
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
    let mut notes = Vec::new();
    let accs = match accounts(profile, o.account) {
        Ok(accs) => accs,
        // 004 FR-024: no profile on the machine, the sources alone go into the copy
        Err(e) if !o.add.is_empty() => {
            notes.push(format!("viberdb: {e}; only the added sources go into the copy"));
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    let caches = sync_caches(profile, o, &accs, &mut notes)?;
    let mut m = start_manifest(&dir, before.as_ref(), &mut notes)?;
    let scope = Scope {
        dir: &dir,
        profile,
        no_files: o.no_files,
        add: o.add,
        keep_own: o.keep_own,
        forget_in: o.forget_in,
        filter: o.filter,
    };
    let mut plans =
        accs.iter().zip(&caches).map(|(acc, d)| plan(&scope, &m, acc, d, &mut notes)).collect::<Result<Vec<_>>>()?;
    check_space(&dir, &plans)?;
    let mut dones = Vec::new();
    let mut failed = false;
    for p in &mut plans {
        let (done, unsupported) = carry_out(&dir, p, &mut notes, o.filter)?;
        failed |= unsupported;
        dones.push(done);
    }
    update_accounts(&mut m, &accs, &plans, o.account);
    let only = only_sources::run(&dir, &mut m, &accs, o, &mut notes)?;
    if before.as_ref().is_none_or(|b| b.accounts != m.accounts) {
        commit(&dir, &mut m, &plans)?;
        for p in &plans {
            for f in &p.gone_files {
                let _ = fs::remove_file(manifest::path_in(&dir, f));
            }
        }
        for o in &only {
            remove_old_generations(&dir, &o.entry);
        }
    }
    manifest::write_readme(&dir)?;
    let mut rows: Vec<Map<String, Value>> = plans.iter().zip(&dones).map(|(p, done)| summary(&dir, p, done)).collect();
    rows.extend(only.iter().map(|o| only_sources::summary(&dir, o)));
    Ok(Outcome { rows, notes, failed })
}

/// Every cache first: a key that does not fit or a profile without accounts changes nothing.
fn sync_caches(
    profile: &Profile,
    o: &Options<'_>,
    accs: &[Account],
    notes: &mut Vec<String>,
) -> Result<Vec<Decrypted>> {
    let mut caches = Vec::new();
    for acc in accs {
        let d = decrypt_in(&o.cache_dir, profile, acc, o.key, o.refresh)?;
        notes.extend(d.lag());
        caches.push(d);
    }
    Ok(caches)
}

/// The manifest a run starts from: the one in DIR, else a new one, saved at once.
fn start_manifest(dir: &Path, before: Option<&Manifest>, notes: &mut Vec<String>) -> Result<Manifest> {
    if let Some(m) = before {
        return Ok(m.clone());
    }
    let m = Manifest { format: manifest::FORMAT, created: now_local(), ..Manifest::default() };
    // the mark of a backup directory comes first: an interrupted first run leaves a backup directory
    if let Err(e) = paths::chmod(dir, 0o700) {
        notes.push(format!("viberdb: could not make {} private: {e}", dir.display()));
    }
    manifest::save(dir, &m)?;
    Ok(m)
}

/// Writes what the plan of an account says: its files and its new history, or, for a schema newer than
/// viberdb knows, the history of the profile kept aside. True in the second case (the run fails).
fn carry_out(
    dir: &Path,
    p: &mut Plan<'_>,
    notes: &mut Vec<String>,
    filter: &filter::ChatFilter,
) -> Result<(Done, bool)> {
    let mut done = Done { missing: p.missing, ..Done::default() };
    if p.unsupported {
        if let Some(fp) = p.rebuild.clone() {
            keep_unsupported(dir, p, &fp, &mut done)?;
        }
        notes.push(format!(
            "viberdb: account {}: the database has schema {}, newer than this viberdb knows; the history of \
             the profile is kept aside in the backup, the history of the copy is not changed; run `viberdb upgrade`",
            p.acc.id,
            p.schema.unwrap_or_default()
        ));
        return Ok((done, true));
    }
    write_files(dir, p, &mut done)?;
    if let Some(fp) = p.rebuild.clone() {
        write_history(dir, p, (&fp, filter), &mut done)?;
    }
    notes.append(&mut done.notes);
    Ok((done, false))
}

/// The entries of the planned accounts in the manifest; accounts that left the profile stay as they are
/// (FR-027).
fn update_accounts(m: &mut Manifest, accs: &[Account], plans: &[Plan<'_>], account: Option<&str>) {
    if account.is_none_or(str::is_empty) {
        for a in &mut m.accounts {
            if !accs.iter().any(|acc| acc.id == a.id) {
                a.in_profile = false;
            }
        }
    }
    for p in plans {
        match m.accounts.iter_mut().find(|a| a.id == p.entry.id) {
            Some(a) => *a = p.entry.clone(),
            None => m.accounts.push(p.entry.clone()),
        }
    }
}

/// The commit of a run that changed the copy: the manifest replaced, then the earlier generations removed.
fn commit(dir: &Path, m: &mut Manifest, plans: &[Plan<'_>]) -> Result<()> {
    m.viberdb = env!("CARGO_PKG_VERSION").to_string();
    m.updated = now_local();
    m.machine = platform::hostname();
    m.platform = platform::name();
    manifest::save(dir, m)?;
    for p in plans {
        remove_old_generations(dir, &p.entry);
    }
    Ok(())
}

/// `--backup DIR`: the history of the account `--account` names (else the default one) and its entry.
pub fn open(dir: &Path, account: Option<&str>) -> Result<(PathBuf, AccountEntry)> {
    let m = manifest::load(dir)?;
    let entry = m.pick(account)?.clone();
    Ok((manifest::path_in(dir, &entry.history), entry))
}

/// `info --backup DIR` (FR-031): what the manifest says, without files and fingerprints.
pub fn info(dir: &Path) -> Result<Map<String, Value>> {
    let m = manifest::load(dir)?;
    let mut info = Map::new();
    info.insert("backup".into(), Value::from(show(dir)));
    for (k, v) in [("created", &m.created), ("updated", &m.updated), ("viberdb", &m.viberdb)] {
        info.insert(k.into(), Value::from(v.clone()));
    }
    info.insert("machine".into(), Value::from(m.machine.clone()));
    info.insert("platform".into(), Value::from(m.platform.clone()));
    let mut accounts = Vec::new();
    for a in &m.accounts {
        let mut v = account_info(a);
        let path = manifest::path_in(dir, &a.history);
        if !a.history.is_empty() && path.is_file() {
            let origins = history::origins(&path)?;
            if !origins.is_empty() {
                v["origins"] = origins.into();
            }
        }
        accounts.push(v);
    }
    info.insert("accounts".into(), accounts.into());
    Ok(info)
}

/// An account of the manifest for `info --backup` (spec FR-031): no files, no fingerprint.
fn account_info(a: &AccountEntry) -> Value {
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

/// `backup DIR --dry-run` (spec 021 FR-008): per account, what the chat filter takes and skips of the profile,
/// and the chats of the copy in DIR it skips now (they stay in the copy until `forget`); nothing is written
/// into DIR. `access`: `--account` and `--key`.
pub fn dry_run(
    profile: &Profile,
    dir: &Path,
    (account, key): (Option<&str>, Option<&str>),
    filter: &filter::ChatFilter,
) -> Result<Outcome> {
    let m = if manifest::exists(dir) { Some(manifest::load(dir)?) } else { None };
    let cache_dir = crate::store::cache::default_dir();
    let (mut rows, mut notes) = (Vec::new(), Vec::new());
    for acc in accounts(profile, account)? {
        let d = decrypt_in(&cache_dir, profile, &acc, key, false)?;
        notes.extend(d.lag());
        let data = Data::open(&d.cache.db, Some(&acc.id))?;
        let skip =
            filter.skipped(&data, true, |n| notes.push(format!("viberdb: account {}: backup filter: {n}", acc.id)))?;
        let mut r = Map::new();
        r.insert("account".into(), acc.id.clone().into());
        let (taken, skipped): (Vec<&crate::history::Chat>, Vec<&crate::history::Chat>) =
            data.chats()?.iter().partition(|c| !skip.contains(&c.id));
        let sum = |v: &[&crate::history::Chat]| v.iter().map(|c| c.messages).sum::<i64>();
        r.insert("chats_taken".into(), taken.len().into());
        r.insert("messages_taken".into(), sum(&taken).into());
        r.insert("chats_skipped".into(), skipped.len().into());
        r.insert("messages_skipped".into(), sum(&skipped).into());
        let (mut copy_chats, mut copy_messages) = (0_usize, 0_i64);
        if let Some(e) = m.as_ref().and_then(|m| m.account(&acc.id)).filter(|e| !e.history.is_empty()) {
            let copy = Data::open(&manifest::path_in(dir, &e.history), Some(&acc.id))?;
            let skip = filter.skipped(&copy, true, |_| ())?;
            for c in copy.chats()?.iter().filter(|c| skip.contains(&c.id) && c.messages > 0) {
                copy_chats += 1;
                copy_messages += c.messages;
            }
        }
        r.insert("copy_chats_skipped".into(), copy_chats.into());
        r.insert("copy_messages_skipped".into(), copy_messages.into());
        rows.push(r);
    }
    Ok(Outcome { rows, notes, failed: false })
}

/// A record of `backup --dry-run` as a line of text.
pub fn dry_run_text(r: &Map<String, Value>) -> String {
    let f = |k: &str| crate::base::json::plain(r.get(k).unwrap_or(&Value::Null));
    format!(
        "{}: the filter takes {} chats ({} messages) and skips {} ({} messages); the copy has {} chats it skips \
         ({} messages), kept until `forget`",
        f("account"),
        f("chats_taken"),
        f("messages_taken"),
        f("chats_skipped"),
        f("messages_skipped"),
        f("copy_chats_skipped"),
        f("copy_messages_skipped")
    )
}

/// A summary record of `backup` as a line of text.
pub fn row_text(r: &Map<String, Value>) -> String {
    let f = |k: &str| crate::base::json::plain(r.get(k).unwrap_or(&Value::Null));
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
    let added = match f("added_messages").as_str() {
        "" | "0" => String::new(),
        n => format!(", {n} from added sources"),
    };
    format!(
        "{}: {} messages ({} new{added}, {} deleted in Viber), {} files copied, {} missing, {} bytes written; {}",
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
