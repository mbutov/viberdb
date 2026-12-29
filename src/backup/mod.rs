//! `viberdb backup DIR` (spec 002): one backup copy in DIR, brought up to the profile on every run, and
//! `backup --check [--repair] DIR`.
//!
//! A run: lock DIR, sync the cache of every account (a key that does not fit changes nothing), plan what
//! to write (a history whose profile changed, files not yet in the copy), check the free space, write the
//! files and bring the histories up to the profile - in place, in one transaction of SQLite (`in_place.rs`,
//! research R12), or under new names -, then commit by replacing the manifest in one rename and remove the
//! histories of the previous generation (research R1, R8). An interrupted run leaves a whole copy; what it
//! wrote is extra, or recorded, by the next run or `--repair`.
//!
//! This file has the run itself (DIR, its lock, the caches, the commit); `plan.rs` decides what a run writes
//! for an account, `generation.rs` writes it, `report.rs` reads the copy for `--backup`, `info` and
//! `--dry-run` and gives the text of the records.

pub mod check;
mod files;
pub mod filter;
pub mod forget;
mod generation;
pub mod history;
mod in_place;
pub mod manifest;
mod only_sources;
mod plan;
mod readme;
mod report;

use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use self::generation::{carry_out, remove_old_generations, summary};
use self::manifest::Manifest;
use self::plan::{Plan, Scope, check_space, plan};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, abspath};
use crate::base::platform;
use crate::store::decrypt::{Decrypted, decrypt_in};
use crate::store::profile::{Account, Profile};
pub use check::check;
pub use report::{dry_run, dry_run_text, info, open, row_text};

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

/// The size of a file, 0 when it is not there.
fn size_of(p: &Path) -> u64 {
    fs::metadata(p).map_or(0, |m| m.len())
}

/// The directory of an account in the copy, private.
fn account_dir(dir: &Path, id: &str) -> Result<PathBuf> {
    let p = dir.join(id);
    paths::create_private_dir(&p).at(&p)?;
    Ok(p)
}

/// `backup DIR`.
pub fn run(profile: &Profile, o: &Options<'_>) -> Result<Outcome> {
    let dir = check_dir(&profile.path, o.dir, o.force)?;
    let _lock = lock(&dir)?;
    let before = if manifest::exists(&dir) { Some(manifest::load(&dir)?) } else { None };
    let mut notes = Vec::new();
    let (accs, caches) = open_accounts(profile, o, &mut notes)?;
    let mut m = start_manifest(&dir, before.as_ref(), &mut notes)?;
    for entry in &mut m.accounts {
        in_place::settle(&dir, entry);
    }
    let scope = Scope {
        dir: &dir,
        profile,
        no_files: o.no_files,
        force: o.force,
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
    readme::write(&dir)?;
    let mut rows: Vec<Map<String, Value>> = plans.iter().zip(&dones).map(|(p, done)| summary(&dir, p, done)).collect();
    rows.extend(only.iter().map(|o| only_sources::summary(&dir, o)));
    Ok(Outcome { rows, notes, failed })
}

/// The accounts to back up with their caches. 004 FR-024: without a profile on the machine, or with one whose
/// config.db has no record of the account and no key opens it, the added sources alone go into the copy.
fn open_accounts(
    profile: &Profile,
    o: &Options<'_>,
    notes: &mut Vec<String>,
) -> Result<(Vec<Account>, Vec<Decrypted>)> {
    let failed = match accounts(profile, o.account) {
        Ok(accs) => match sync_caches(profile, o, &accs, notes) {
            Ok(caches) => return Ok((accs, caches)),
            Err(e) if accs.iter().any(Account::activated) => return Err(e),
            Err(e) => e,
        },
        Err(e) => e,
    };
    if o.add.is_empty() {
        return Err(failed);
    }
    notes.push(format!("viberdb: {failed}; only the added sources go into the copy"));
    Ok((Vec::new(), Vec::new()))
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
    for entry in &m.accounts {
        in_place::unmark(dir, entry);
    }
    for p in plans {
        remove_old_generations(dir, &p.entry);
    }
    Ok(())
}
