//! The plan of a run of `backup DIR` for one account: whether its history is built again (by the fingerprint
//! of the cache pages and the content of the history, the added sources, the chat filter), which files go
//! into the copy, where the deletions of the owner leave it; and the check of the free space before anything
//! is written (FR-013).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::files::{
    Copy, plan_avatars, plan_message_files, plan_profile_source_files, plan_source_avatars, plan_source_files,
};
use super::manifest::{self, AccountEntry, Manifest};
use super::{Source, filter, history, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::show;
use crate::base::platform;
use crate::history::Data;
use crate::store::decrypt::Decrypted;
use crate::store::profile::{Account, Profile};

/// Room kept free on top of what a run writes.
const SPARE_BYTES: u64 = 1 << 20;

/// What a run does for one account.
pub(super) struct Plan<'a> {
    pub(super) acc: &'a Account,
    pub(super) d: &'a Decrypted,
    pub(super) entry: AccountEntry,
    /// the history is built again: the fingerprint of the profile it will come from
    pub(super) rebuild: Option<String>,
    /// files to copy into the copy
    pub(super) copies: Vec<Copy>,
    /// files of messages neither in the copy nor on the machine
    pub(super) missing: i64,
    /// the schema of the profile
    pub(super) schema: Option<i64>,
    /// the profile is in a schema newer than viberdb knows: its history is only kept aside (FR-026)
    pub(super) unsupported: bool,
    /// the histories of this account in the added sources, with their fingerprints (spec 004) and the source
    /// as given to `--add` (spec 021 FR-012)
    pub(super) sources: Vec<(PathBuf, String, String)>,
    /// a damaged history of the copy does not stop the run (`--force`)
    pub(super) force: bool,
    /// where the deletions of the owner leave the copy (spec 020)
    pub(super) forget: history::Forget,
    /// files of messages the owner deleted that leave the copy after the commit
    pub(super) gone_files: Vec<String>,
    /// the chats of the profile the filter of the copy skips (spec 021)
    pub(super) skip: HashSet<i64>,
    /// the files this run copied in (paths in the copy)
    pub(super) copied: HashSet<String>,
}

/// Where and what a run copies.
pub(super) struct Scope<'a> {
    /// DIR, absolute
    pub(super) dir: &'a Path,
    pub(super) profile: &'a Profile,
    pub(super) no_files: bool,
    /// a missing or damaged history does not stop the run (`--force`)
    pub(super) force: bool,
    pub(super) add: &'a [Source],
    pub(super) keep_own: bool,
    pub(super) forget_in: &'a [String],
    pub(super) filter: &'a filter::ChatFilter,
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
        force: false,
        forget: history::Forget::Nothing,
        gone_files: Vec::new(),
        skip: HashSet::new(),
        copied: HashSet::new(),
    }
}

/// What the run does for the account `acc` whose cache is synced (`d`), by the manifest `m`.
pub(super) fn plan<'a>(
    scope: &Scope<'_>,
    m: &Manifest,
    acc: &'a Account,
    d: &'a Decrypted,
    notes: &mut Vec<String>,
) -> Result<Plan<'a>> {
    let Scope { dir, profile, no_files, add, force, .. } = *scope;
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
    // a history of another size than the manifest says is looked at (and, damaged, stops the run) also when the
    // profile did not change
    let have_history =
        super::generation::current_history(dir, &entry, force)?.is_some_and(|h| size_of(&h) == entry.history_size);
    let sources = source_histories(add, &acc.id)?;
    let fps: Vec<String> = sources.iter().map(|(_, fp, _)| fp.clone()).collect();
    let added_before = fps.iter().all(|fp| entry.sources.contains(fp));
    let data = Data::open(&d.cache.db, Some(&acc.id))?;
    let skip = scope
        .filter
        .skipped(&data, true, |n| notes.push(format!("viberdb: account {}: backup filter: {n}", acc.id)))?;
    let forget = own_policy(scope, acc, d, notes)?;
    let policy = forget.describe();
    // a history built under another filter is built again (spec 021)
    // and one that still holds what the owner deleted (spec 020)
    let current = have_history
        && entry.history_format == history::FORMAT
        && added_before
        && entry.filter == scope.filter.describe()
        && (policy.is_empty() || entry.own_deletions == policy);
    // other pages, the same rows: Viber writes read marks and statuses all the time (#191); the chats the
    // filter skips change nothing either (spec 021 FR-006)
    let same = current
        && (entry.fingerprint == fingerprint
            || (!entry.content.is_empty() && data.content_fingerprint_without(&skip)? == entry.content));
    let (copies, missing) =
        if no_files { (Vec::new(), 0) } else { plan_files(profile, add, (acc, d, &data), &entry, &skip)? };
    let rebuild = (!same).then_some(fingerprint);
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
        force,
        forget,
        gone_files: Vec::new(),
        skip,
        copied: HashSet::new(),
    })
}

/// The files of messages neither on the machine nor in a source.
fn count_of_missing(lacking: &HashSet<String>, from_sources: &[Copy]) -> i64 {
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
    skip: &HashSet<i64>,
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
    let mut chats = HashSet::new();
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

/// What a merge takes from a source, as the end of its fingerprint: a source merged when less was taken (before the
/// side tables, 004 FR-028) is merged once more. To be changed when a merge takes more.
const TAKES: &str = "sides";

/// The history of the account `id` in each added source (spec 004) with its fingerprint
/// `<path>|<size>|<mtime>|<TAKES>` and the source as given (its directory or file, spec 021 FR-012); a source without
/// this account adds nothing to it.
pub(super) fn source_histories(add: &[Source], id: &str) -> Result<Vec<(PathBuf, String, String)>> {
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
                super::in_place::recover(dir, e);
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
        out.push((path.clone(), format!("{}|{}|{mtime}|{TAKES}", show(&path), meta.len()), label));
    }
    Ok(out)
}

/// Fails before anything is written when DIR has not room for what the plans write (FR-013).
pub(super) fn check_space(dir: &Path, plans: &[Plan<'_>]) -> Result<()> {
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
