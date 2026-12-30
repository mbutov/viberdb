//! Accounts that only the added sources have (spec 004 FR-004) and a run without a profile (FR-024): the
//! history of such an account comes from the sources alone, and none of its messages was seen in a
//! profile, so a later run from a profile with this account never marks them deleted for their absence.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::files::{Copied, Copy, copy_in, plan_profile_source_files, plan_source_files};
use super::filter::ChatFilter;
use super::generation::{check_whole, current_history, keep_previous, unreadable_note};
use super::manifest::{self, AccountEntry, FileEntry, Manifest};
use super::plan::source_histories;
use super::{Options, Source, account_dir, history, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::show;
use crate::store::profile::Account;

/// The histories of an account in the sources, with their fingerprints and the sources as given.
type Histories = Vec<(PathBuf, String, String)>;

/// An account of the sources the profile does not have, and what its run did.
pub(super) struct Only {
    pub(super) entry: AccountEntry,
    pub(super) added: i64,
    pub(super) bytes: u64,
    /// files of the sources that cannot be read
    pub(super) unreadable: usize,
}

/// The accounts the sources have and `known` (the accounts of the profile) lacks; with `wanted`, that one
/// only. Each with the histories it has in the sources and their fingerprints.
pub(super) fn accounts(add: &[Source], known: &[&str], wanted: Option<&str>) -> Result<Vec<(String, Histories)>> {
    let mut ids: Vec<String> = Vec::new();
    for src in add {
        let found: Vec<String> = match src {
            Source::Copy(dir) => {
                manifest::load(dir)?.accounts.into_iter().filter(|e| !e.history.is_empty()).map(|e| e.id).collect()
            }
            other => other.histories().unwrap_or_default().iter().map(|(id, _)| id.clone()).collect(),
        };
        for id in found {
            if !known.contains(&id.as_str()) && wanted.is_none_or(|w| w.is_empty() || w == id) && !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    ids.into_iter().map(|id| Ok((id.clone(), source_histories(add, &id)?))).collect()
}

/// The chats of the history at `part` the filter does not take by kind or name (ids belong to another
/// machine).
fn rejected(part: &Path, id: &str, filter: &ChatFilter) -> Result<std::collections::HashSet<i64>> {
    filter.skipped(&crate::history::Data::open(part, Some(id))?, false, |_| ())
}

/// The history at `part` (a copy of the one of the copy, or of a source when `new`) made a history of a
/// source alone; a new one without what the filter does not take (spec 021 FR-005).
fn start(part: &Path, (id, label): (&str, &str), filter: &ChatFilter, new: bool) -> Result<history::Built> {
    let built = history::start_from_source(part, new.then_some(label))?;
    if !new || filter.is_default() {
        return Ok(built);
    }
    history::strip(&rusqlite::Connection::open(part)?, &rejected(part, id, filter)?)?;
    history::holding(part)
}

/// What the history at `part` holds after the sources; with a filter without the chats it left without
/// messages, and no free page keeps a text of them (spec 021).
fn finish(part: &Path, id: &str, filter: &ChatFilter) -> Result<history::Built> {
    if !filter.is_default() {
        history::drop_skipped(part, &rejected(part, id, filter)?)?;
        crate::base::sqlite::vacuum(part)?;
    }
    history::holding(part)
}

/// The next history of the account `id` from `sources`: the history the copy has (else the first source)
/// with the other sources merged; nothing when every source was merged before (FR-015).
pub(super) fn write(
    dir: &Path,
    m: &Manifest,
    (id, sources): (&str, &[(PathBuf, String, String)]),
    o: &Options<'_>,
    notes: &mut Vec<String>,
) -> Result<Only> {
    let filter = o.filter;
    let mut entry = m.account(id).cloned().unwrap_or_else(|| AccountEntry::new(id));
    entry.in_profile = false;
    let current = current_history(dir, &entry, o.force)?;
    let fresh: Vec<&(PathBuf, String, String)> =
        // a history started anew (`--force`) takes every source again
        sources.iter().filter(|(_, fp, _)| current.is_none() || !entry.sources.contains(fp)).collect();
    let whole = current.as_ref().is_none_or(|h| size_of(h) == entry.history_size);
    if fresh.is_empty() && current.is_some() && whole {
        return Ok(Only { entry, added: 0, bytes: 0, unreadable: 0 });
    }
    if let Some(h) = &current
        && check_whole(h, &entry, o.force, notes)?
    {
        return fail(format!("{} is damaged, and this account is not in the profile to start it anew", show(h)));
    }
    let adir = account_dir(dir, id)?;
    let generation = entry.generation + 1;
    let name = format!("history-{generation}.db");
    let part = adir.join(format!(".{name}.part"));
    let (base, label, rest) = match &current {
        Some(h) => (h.clone(), String::new(), &fresh[..]),
        None => (fresh[0].0.clone(), fresh[0].2.clone(), &fresh[1..]),
    };
    crate::base::sqlite::copy_file(&base, &part)?;
    crate::base::paths::chmod(&part, 0o600).at(&part)?;
    let built = start(&part, (id, &label), filter, current.is_none())?;
    let first = if current.is_none() { built.messages } else { 0 };
    let added = first + merge_rest(&part, id, rest, filter, notes)?;
    let built = finish(&part, id, filter)?;
    let mut bytes = 0;
    if let Some(h) = &current {
        // a newer source took the history up (FR-025)
        bytes += keep_previous(dir, &mut entry, h, built.schema)?;
    }
    File::options().write(true).open(&part).and_then(|f| f.sync_all()).at(&part)?;
    let target = adir.join(&name);
    fs::rename(&part, &target).at(&target)?;
    crate::base::paths::sync_dir(&adir);
    entry.history = format!("{id}/{name}");
    entry.generation = generation;
    entry.history_size = size_of(&target);
    entry.history_md5 = crate::base::hash::md5_file(&target).unwrap_or_default();
    entry.history_format = history::FORMAT;
    entry.schema_version = built.schema;
    entry.viber_version = built.viber_version;
    entry.messages = built.messages;
    entry.deleted = built.deleted;
    for (_, fp, _) in sources {
        if !entry.sources.contains(fp) {
            entry.sources.push(fp.clone());
        }
    }
    let mut unreadable = 0;
    if !o.no_files {
        let taken = (!filter.is_default()).then(|| history::tokens(&target)).transpose()?;
        let (copied, lost) = copy_files(dir, &mut entry, o.add, taken.as_ref(), notes)?;
        bytes += copied;
        unreadable = lost;
    }
    Ok(Only { unreadable, bytes: bytes + entry.history_size, entry, added })
}

/// Merges the sources `rest` into the history at `part`; the messages they brought.
fn merge_rest(
    part: &Path,
    id: &str,
    rest: &[&(PathBuf, String, String)],
    filter: &ChatFilter,
    notes: &mut Vec<String>,
) -> Result<i64> {
    let mut added = 0;
    let now_ms = chrono::Utc::now().timestamp_millis();
    for (src, _, from) in rest {
        let skip = rejected(part, id, filter)?;
        let a = history::add_source_filtered(part, src, id, now_ms, (&skip, filter, from))?;
        added += a.messages;
        for (token, seconds) in &a.apart {
            notes.push(format!(
                "viberdb: account {id}: message {token} has a time {seconds} s away in {}; the time the copy had is kept",
                show(src)
            ));
        }
    }
    Ok(added)
}

/// The files and thumbnails of messages of the account of `entry` that the source copies and profile copies
/// among `add` have and the copy lacks (004 FR-011), copied in; the bytes written, and how many
/// files cannot be read. A file that went away meanwhile is left out.
/// `taken`: with a filter (spec 021), the tokens of the messages the history kept; files of other messages are
/// not copied.
fn copy_files(
    dir: &Path,
    entry: &mut AccountEntry,
    add: &[Source],
    taken: Option<&std::collections::HashSet<i64>>,
    notes: &mut Vec<String>,
) -> Result<(u64, usize)> {
    let id = entry.id.clone();
    let mut copies = plan_source_files(&Source::copies(add), &id, entry, &[])?;
    let planned: Vec<&Copy> = copies.iter().collect();
    let from_profiles = plan_profile_source_files(&Source::profiles(add, &id), &id, entry, &planned)?;
    copies.extend(from_profiles);
    if let Some(taken) = taken {
        copies.retain(|c| c.entry.token.as_i64().is_none_or(|t| t == 0 || taken.contains(&t)));
    }
    let added = super::now_local();
    let mut bytes = 0;
    let (mut unreadable, mut first) = (0, None);
    for c in copies {
        match copy_in(&c.from, &manifest::path_in(dir, &c.entry.path))? {
            Copied::Done(size, md5) => {
                bytes += size;
                entry.files.push(FileEntry { size, md5, added: added.clone(), ..c.entry });
            }
            Copied::Gone => {}
            Copied::Unreadable(why) => {
                first.get_or_insert_with(|| format!("{}: {why}", show(&c.from)));
                unreadable += 1;
            }
        }
    }
    if let Some(first) = first {
        notes.push(unreadable_note(&id, unreadable, &first));
    }
    Ok((bytes, unreadable))
}

/// The accounts only the added sources have (004 FR-004): their histories written, their entries in `m`.
pub(super) fn run(
    dir: &Path,
    m: &mut Manifest,
    accs: &[Account],
    o: &Options<'_>,
    notes: &mut Vec<String>,
) -> Result<Vec<Only>> {
    let known: Vec<&str> = accs.iter().map(|a| a.id.as_str()).collect();
    let mut out = Vec::new();
    for (id, sources) in accounts(o.add, &known, o.account)? {
        let only = write(dir, m, (&id, &sources), o, notes)?;
        match m.accounts.iter_mut().find(|e| e.id == id) {
            Some(e) => *e = only.entry.clone(),
            None => m.accounts.push(only.entry.clone()),
        }
        out.push(only);
    }
    Ok(out)
}

/// The record of an account only the sources have.
pub(super) fn summary(dir: &Path, o: &Only) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("account".into(), o.entry.id.clone().into());
    r.insert("path".into(), show(&manifest::path_in(dir, &o.entry.history)).into());
    r.insert("state".into(), "".into());
    r.insert("messages".into(), o.entry.messages.into());
    r.insert("new_messages".into(), 0.into());
    r.insert("added_messages".into(), o.added.into());
    r.insert("files".into(), 0.into());
    r.insert("missing_files".into(), 0.into());
    r.insert("deleted".into(), o.entry.deleted.into());
    r.insert("bytes".into(), o.bytes.into());
    r
}
