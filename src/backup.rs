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

use crate::decrypt::{Decrypted, decrypt_in};
use crate::error::{IoContext, Result, fail};
use crate::history;
use crate::manifest::{self, AccountEntry, Manifest};
use crate::paths::{self, abspath, show};
use crate::platform;
use crate::profile::{Account, Profile};

/// Room kept free on top of what a run writes.
const SPARE_BYTES: u64 = 1 << 20;

/// What `backup` is asked to do.
pub struct Options<'a> {
    pub dir: &'a Path,
    #[allow(dead_code)] // files of messages: next phase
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
}

/// The size of a file, 0 when it is not there.
fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

fn plan<'a>(dir: &Path, m: &Manifest, acc: &'a Account, d: &'a Decrypted) -> Result<Plan<'a>> {
    let mut entry = m.account(&acc.id).cloned().unwrap_or_else(|| AccountEntry::new(&acc.id));
    entry.nick = acc.nick.clone();
    entry.default = acc.default;
    entry.in_profile = true;
    let fingerprint = crate::cache::fingerprint(&d.cache)?;
    let have_history = !entry.history.is_empty() && manifest::path_in(dir, &entry.history).is_file();
    let same = have_history && entry.fingerprint == fingerprint && entry.history_format == history::FORMAT;
    Ok(Plan { acc, d, entry, rebuild: (!same).then_some(fingerprint) })
}

/// Fails before anything is written when DIR has not room for what the plans write (FR-013).
fn check_space(dir: &Path, plans: &[Plan<'_>]) -> Result<()> {
    let mut need = SPARE_BYTES;
    for p in plans.iter().filter(|p| p.rebuild.is_some()) {
        need += size_of(&p.d.cache.db);
        if !p.entry.history.is_empty() {
            need += size_of(&manifest::path_in(dir, &p.entry.history));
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
    e.profile_schema_version = built.schema;
    e.key_scheme = p.d.key_scheme.to_string();
    e.messages = built.messages;
    e.deleted = built.deleted;
    done.new_messages = built.new_messages;
    done.bytes += e.history_size;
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
        plans.push(plan(&dir, &m, acc, d)?);
    }
    check_space(&dir, &plans)?;
    let mut rows = Vec::new();
    let mut dones = Vec::new();
    for p in &mut plans {
        let mut done = Done::default();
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
    Ok(Outcome { rows, failed: false })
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
