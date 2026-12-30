//! What a run of `backup DIR` writes for one account by its plan: the files copied in, the next generation of
//! its history (built under a `.part` name, then renamed; the previous one kept aside when the schema
//! changes, FR-025), the history of a profile in a schema viberdb does not know (FR-026), and after the
//! commit the removal of earlier generations; the record of the account.

use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::files::{Copied, copy_file, copy_in};
use super::manifest::{self, AccountEntry, FileEntry, Kept};
use super::plan::Plan;
use super::{account_dir, filter, history, in_place, now_local, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, show};
use crate::history::Data;

/// The counts of a run for one account.
#[derive(Default)]
pub(super) struct Done {
    new_messages: i64,
    /// messages the added sources brought (spec 004)
    added: i64,
    files: i64,
    missing: i64,
    bytes: u64,
    /// files that are there and cannot be read
    unreadable: usize,
    /// lines for stderr: messages whose time differs between the sources (004 FR-010)
    notes: Vec<String>,
}

/// Copies the planned files; one that went away meanwhile, or cannot be read, counts as missing.
fn write_files(dir: &Path, p: &mut Plan<'_>, done: &mut Done) -> Result<()> {
    let added = now_local();
    let mut first = None;
    for c in std::mem::take(&mut p.copies) {
        let to = manifest::path_in(dir, &c.entry.path);
        match copy_in(&c.from, &to)? {
            Copied::Done(size, md5) => {
                done.files += 1;
                done.bytes += size;
                p.copied.insert(c.entry.path.clone());
                p.entry.files.push(FileEntry { size, md5, added: added.clone(), ..c.entry });
            }
            lost => {
                if let Copied::Unreadable(why) = lost {
                    first.get_or_insert_with(|| format!("{}: {why}", show(&c.from)));
                    done.unreadable += 1;
                }
                if c.entry.kind == "file" {
                    done.missing += 1;
                }
            }
        }
    }
    if let Some(first) = first {
        done.notes.push(unreadable_note(&p.acc.id, done.unreadable, &first));
    }
    Ok(())
}

/// The line about the files a run left out; the next run tries them again.
pub(super) fn unreadable_note(id: &str, n: usize, first: &str) -> String {
    format!("viberdb: account {id}: files that cannot be read are not in the copy: {n} (the first is {first})")
}

/// Writes what the plan of an account says: its files and its new history, or, for a schema newer than
/// viberdb knows, the history of the profile kept aside. True in the second case, and when a file could not be read (the run fails).
pub(super) fn carry_out(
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
    let failed = done.unreadable > 0;
    Ok((done, failed))
}

/// The history the manifest names for the account, None when it has none yet. One that is not there stops the
/// run: a new one would lack what was deleted in Viber, and the file, once back, would be removed as an extra
/// one. `force` (`--force`) starts anew.
pub(super) fn current_history(dir: &Path, entry: &AccountEntry, force: bool) -> Result<Option<PathBuf>> {
    if entry.history.is_empty() {
        return Ok(None);
    }
    let path = manifest::path_in(dir, &entry.history);
    if path.is_file() {
        return Ok(Some(path));
    }
    if force {
        return Ok(None);
    }
    fail(format!(
        "{} is missing: the history of the copy, with what was deleted in Viber. Put the file back (from a \
         snapshot or another copy of the directory), or pass --force to start a new history from what Viber has \
         now; nothing was changed",
        path.display()
    ))
}

/// A history that is not as the manifest says: a damaged one stops the run (what cannot be read would be lost
/// without a word) unless `force` (true then), one changed by another program is taken as it is, with a note.
pub(super) fn check_whole(path: &Path, entry: &AccountEntry, force: bool, notes: &mut Vec<String>) -> Result<bool> {
    if size_of(path) == entry.history_size
        && crate::base::hash::md5_file(path).as_deref() == Some(entry.history_md5.as_str())
    {
        return Ok(false);
    }
    if super::check::history_sound(path) {
        notes.push(format!("viberdb: {} was changed by another program; it is taken as it is now", path.display()));
        return Ok(false);
    }
    if force {
        return Ok(true);
    }
    fail(format!(
        "{} is damaged. Put a whole file back (from a snapshot or another copy of the directory), or pass --force \
         to carry over what can be read of it; the history was not changed",
        path.display()
    ))
}

/// Brings the history of the account up to the profile: the current one in place when that is possible
/// (`in_place`), else the next generation under its final name (not yet in the manifest); updates the entry.
fn write_history(
    dir: &Path,
    p: &mut Plan<'_>,
    (fingerprint, filter): (&str, &filter::ChatFilter),
    done: &mut Done,
) -> Result<()> {
    let state = State { fingerprint, filter: filter.describe() };
    if let Some(u) = in_place::update(dir, p, &state.filter, &mut done.notes) {
        done.new_messages = u.built.new_messages;
        done.bytes += u.bytes;
        p.entry.history_size = u.size;
        p.entry.history_md5 = u.md5;
        record(p, state, u.built, u.content);
        return Ok(());
    }
    let mut old = current_history(dir, &p.entry, p.force)?;
    let damaged = old.as_ref().map_or(Ok(false), |old| check_whole(old, &p.entry, p.force, &mut done.notes))?;
    let adir = account_dir(dir, &p.acc.id)?;
    let generation = p.entry.generation + 1;
    let name = format!("history-{generation}.db");
    let part = adir.join(format!(".{name}.part"));
    crate::store::cache::copy_to(&p.d.cache, &part)?;
    // what this state of the profile shows, before the history is built on the copy
    let content = Data::open(&part, Some(&p.acc.id))?.content_fingerprint_without(&p.skip)?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut built = if damaged {
        salvage(p, &part, &mut old, now_ms, done)?
    } else {
        history::build_forgetting(&part, old.as_deref(), &p.acc.id, now_ms, (&p.forget, &p.skip))?
    };
    forget_files(p, &built.dropped);
    if let Some(added) = add_sources(&part, p, now_ms, done, filter)? {
        built.schema = added.schema;
    }
    if !filter.is_default() {
        history::drop_skipped(&part, &p.skip)?;
        prune_files(p, &part, done)?;
    }
    if !p.sources.is_empty() || !filter.is_default() {
        let held = history::holding(&part)?;
        (built.messages, built.deleted) = (held.messages, held.deleted);
    }
    if p.forget != history::Forget::Nothing || !p.skip.is_empty() {
        // no free page keeps a text the owner deleted (also those Viber left in its own file; spec 020 FR-003),
        // nor one of a chat the filter skips (spec 021)
        crate::base::sqlite::vacuum(&part)?;
    }
    // with write access: Windows flushes only a file opened for writing
    File::options().write(true).open(&part).and_then(|f| f.sync_all()).at(&part)?;
    if let Some(old) = &old {
        done.bytes += keep_previous(dir, &mut p.entry, old, built.schema)?;
    }
    let target = adir.join(&name);
    fs::rename(&part, &target).at(&target)?;
    paths::sync_dir(&adir);
    let e = &mut p.entry;
    e.history = format!("{}/{name}", p.acc.id);
    e.generation = generation;
    e.history_size = size_of(&target);
    e.history_md5 = crate::base::hash::md5_file(&target).unwrap_or_default();
    done.new_messages = built.new_messages;
    done.bytes += e.history_size;
    record(p, state, built, content);
    Ok(())
}

/// The next history from a damaged one (`--force`): with what can be read of it, or, when it does not let itself
/// be read, from the profile alone. The damaged file stays in the copy under another name.
fn salvage(
    p: &Plan<'_>,
    part: &Path,
    old: &mut Option<PathBuf>,
    now_ms: i64,
    done: &mut Done,
) -> Result<history::Built> {
    let Some(from) = old.clone() else { return fail("no history to read") };
    let kept = from.with_extension("db.damaged");
    copy_file(&from, &kept)?;
    match history::build_forgetting(part, Some(&from), &p.acc.id, now_ms, (&p.forget, &p.skip)) {
        Ok(built) => {
            done.notes.push(format!(
                "viberdb: {} was damaged; what can be read of it is carried over, the damaged file is kept as {}",
                show(&from),
                show(&kept)
            ));
            Ok(built)
        }
        Err(e) => {
            done.notes.push(format!(
                "viberdb: {} is damaged and nothing of it can be carried over ({e}): a new history is started from \
                 what Viber has now, the damaged file is kept as {}",
                show(&from),
                show(&kept)
            ));
            *old = None;
            // the failed try may have changed it
            crate::store::cache::copy_to(&p.d.cache, part)?;
            history::build_forgetting(part, None, &p.acc.id, now_ms, (&p.forget, &p.skip))
        }
    }
}

/// What a history was built from: the pages of the profile and the chat filter.
struct State<'a> {
    fingerprint: &'a str,
    filter: String,
}

/// The entry of the account after its history was brought up to the profile.
fn record(p: &mut Plan<'_>, state: State<'_>, built: history::Built, content: String) {
    let e = &mut p.entry;
    e.history_format = history::FORMAT;
    e.fingerprint = state.fingerprint.to_string();
    e.content = content;
    e.state = p.d.report.synced.clone();
    e.viber_version = built.viber_version;
    e.schema_version = built.schema;
    e.profile_schema_version = p.schema;
    e.key_scheme = p.d.key_scheme.to_string();
    e.messages = built.messages;
    e.deleted = built.deleted;
    e.filter = state.filter;
    e.own_deletions = p.forget.describe();
}

/// The file entries of the messages the owner deleted that left the history: out of the manifest, their
/// files removed after the commit.
fn forget_files(p: &mut Plan<'_>, dropped: &[i64]) {
    if dropped.is_empty() {
        return;
    }
    let dropped: HashSet<i64> = dropped.iter().copied().collect();
    let (gone, kept): (Vec<FileEntry>, Vec<FileEntry>) = std::mem::take(&mut p.entry.files)
        .into_iter()
        .partition(|f| f.token.as_i64().is_some_and(|t| dropped.contains(&t)));
    p.entry.files = kept;
    p.gone_files.extend(gone.into_iter().map(|f| f.path));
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
pub(super) fn keep_previous(dir: &Path, entry: &mut AccountEntry, old: &Path, schema: Option<i64>) -> Result<u64> {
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
    p.gone_files.extend(thin_out(&mut p.entry.unsupported));
    Ok(())
}

/// How many days of databases of an unknown schema stay in the copy.
const KEPT_DAYS: usize = 7;

/// The service comes here after every change Viber makes, each time with a whole database: of `kept`, in time
/// order, the last one of each day stays, for the last days. The paths of the others.
fn thin_out(kept: &mut Vec<Kept>) -> Vec<String> {
    let day = |k: &Kept| k.time.get(..10).unwrap_or_default().to_string();
    let mut days: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for k in std::mem::take(kept).into_iter().rev() {
        if days.len() < KEPT_DAYS && !days.contains(&day(&k)) {
            days.push(day(&k));
            kept.push(k);
        } else {
            out.push(k.path);
        }
    }
    kept.reverse();
    out
}

/// After the commit: histories of earlier generations and leftovers of interrupted runs in the directory
/// of the account. A file another process has open (Windows) stays, as an extra file.
pub(super) fn remove_old_generations(dir: &Path, entry: &AccountEntry) {
    let adir = dir.join(&entry.id);
    let current = entry.history.rsplit('/').next().unwrap_or_default().to_string();
    let Ok(list) = fs::read_dir(&adir) else { return };
    for e in list.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let history = name.starts_with("history-") && name.ends_with(".db") && name != current;
        let leftover = name.starts_with(".history-") || name.starts_with(".viberdb-") || name.ends_with("-journal");
        // the journal of the current history is what an interrupted update of it is rolled back by
        let leftover = leftover && (current.is_empty() || name != format!("{current}-journal"));
        if history || leftover {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub(super) fn summary(dir: &Path, p: &Plan<'_>, done: &Done) -> Map<String, Value> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_database_of_each_day_stays() {
        let kept = |time: &str| Kept { time: time.into(), path: time.into(), ..Kept::default() };
        let mut all: Vec<Kept> = (1..=9).map(|d| kept(&format!("2026-12-0{d} 10:00:00"))).collect();
        all.push(kept("2026-12-09 11:00:00"));
        let gone = thin_out(&mut all);
        assert_eq!(gone, ["2026-12-09 10:00:00", "2026-12-02 10:00:00", "2026-12-01 10:00:00"]);
        assert_eq!(all.len(), KEPT_DAYS);
        assert_eq!((all[0].time.as_str(), all[6].time.as_str()), ("2026-12-03 10:00:00", "2026-12-09 11:00:00"));
    }
}
