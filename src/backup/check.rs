//! `backup --check [--repair] DIR` (spec 002 FR-019, research R9).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::Map;

use super::files::copy_file;
use super::manifest::{self, AccountEntry};
use super::{Outcome, in_place, lock};
use crate::base::error::{IoContext, Result};
use crate::base::paths::abspath;
use crate::base::sqlite;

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
        Ok(_) if crate::base::hash::md5_file(path).as_deref() != Some(md5) => Some("md5 differs from the manifest"),
        Ok(_) => None,
    }
}

/// Whether SQLite finds the history sound; an empty file is a sound database to it, but not a history.
pub(super) fn history_sound(path: &Path) -> bool {
    let sound = |c: rusqlite::Connection| -> rusqlite::Result<bool> {
        let tables: i64 = c.query_row("select count(*) from sqlite_master", [], |r| r.get(0))?;
        Ok(tables > 0 && c.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))? == "ok")
    };
    sqlite::open_ro(path).is_ok_and(|c| sound(c).unwrap_or(false))
}

/// `backup --check [--repair] DIR` (FR-019, research R9): the histories, the files of the manifest and
/// the files that are not in it. Problems go to stderr as paths inside the copy, without any text of
/// the history.
pub fn check(dir: &Path, repair: bool) -> Result<Outcome> {
    let dir = abspath(dir);
    manifest::load(&dir)?;
    let _lock = lock(&dir)?;
    // under the lock: an update may have ended meanwhile
    let mut m = manifest::load(&dir)?;
    let mut c = Checker { dir: &dir, repair, notes: Vec::new() };
    let mut failed = c.leftovers()?;
    c.interrupted(&mut m)?;
    let mut rows = Vec::new();
    for a in &m.accounts {
        let n = c.account(a);
        failed |= n.problems > 0;
        let mut r = Map::new();
        r.insert("account".into(), a.id.clone().into());
        r.insert("files".into(), a.files.len().into());
        r.insert("problems".into(), n.problems.into());
        r.insert("removed".into(), n.removed.into());
        r.insert("restored".into(), n.restored.into());
        rows.push(r);
    }
    Ok(Outcome { rows, notes: c.notes, failed, lagging: false })
}

/// A check of DIR under way: the lines for stderr so far.
struct Checker<'a> {
    dir: &'a Path,
    repair: bool,
    notes: Vec<String>,
}

/// What the check found in the part of one account.
#[derive(Default)]
struct Counts {
    problems: i64,
    removed: i64,
    restored: i64,
}

impl Checker<'_> {
    fn say(&mut self, rel: &str, what: &str) {
        self.notes.push(format!("{rel}: {what}"));
    }

    /// Temporary files of an interrupted run at the top of DIR (other files there are not ours); true when
    /// one stays.
    fn leftovers(&mut self) -> Result<bool> {
        let mut failed = false;
        for e in fs::read_dir(self.dir).at(self.dir)?.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".viberdb-") && name.ends_with(".part") {
                if self.repair && fs::remove_file(e.path()).is_ok() {
                    self.say(&name, "extra, removed");
                } else {
                    self.say(&name, "extra (not in the manifest)");
                    failed = true;
                }
            }
        }
        Ok(failed)
    }

    /// Updates in place that were interrupted: SQLite rolls back what was not committed, and `repair` records
    /// the history as it is in the manifest.
    fn interrupted(&mut self, m: &mut manifest::Manifest) -> Result<()> {
        let mut settled = false;
        for a in &mut m.accounts {
            in_place::roll_back(self.dir, a);
            if self.repair && in_place::settle(self.dir, a) {
                self.say(&a.history, "an update was interrupted, recorded as it is");
                settled = true;
            }
        }
        if settled {
            manifest::save(self.dir, m)?;
            for a in &m.accounts {
                in_place::unmark(self.dir, a);
            }
        }
        Ok(())
    }

    fn account(&mut self, a: &AccountEntry) -> Counts {
        let mut n = Counts::default();
        let sound = self.histories(a, &mut n);
        self.files(a, &mut n);
        self.extra(a, sound, &mut n);
        n
    }

    /// The history, the histories kept before a change of schema and those of an unknown schema; false when one is
    /// missing or damaged.
    fn histories(&mut self, a: &AccountEntry, n: &mut Counts) -> bool {
        let before = n.problems;
        if !a.history.is_empty() {
            let path = manifest::path_in(self.dir, &a.history);
            let interrupted = in_place::interrupted(self.dir, a);
            let what = interrupted
                .then_some("an update was interrupted; the next `backup` or --repair records the history")
                .or_else(|| file_problem(&path, a.history_size, &a.history_md5))
                .or_else(|| (!history_sound(&path)).then_some("damaged (SQLite integrity check)"));
            if let Some(what) = what {
                self.say(&a.history, what);
                n.problems += 1;
            }
        }
        for k in a.schema_changes.iter().chain(&a.unsupported) {
            if let Some(what) = file_problem(&manifest::path_in(self.dir, &k.path), k.size, &k.md5) {
                self.say(&k.path, what);
                n.problems += 1;
            }
        }
        n.problems == before
    }

    /// The files of messages and avatars; with `repair` a damaged one is copied again from the machine.
    fn files(&mut self, a: &AccountEntry, n: &mut Counts) {
        for f in &a.files {
            let path = manifest::path_in(self.dir, &f.path);
            let Some(what) = file_problem(&path, f.size, &f.md5) else { continue };
            let source = Path::new(&f.source);
            let again = self.repair
                && file_problem(source, f.size, &f.md5).is_none()
                && copy_file(source, &path).is_ok_and(|(size, md5)| size == f.size && md5 == f.md5);
            if again {
                self.say(&f.path, &format!("{what}, restored from the machine"));
                n.restored += 1;
            } else {
                self.say(&f.path, what);
                n.problems += 1;
            }
        }
    }

    /// Files in the directory of the account the manifest does not name; `repair` removes them, but no database
    /// while a history of the account is missing or damaged (not `sound`): it may be what is left of it.
    fn extra(&mut self, a: &AccountEntry, sound: bool, n: &mut Counts) {
        let known: HashSet<&str> = a.known_paths().into_iter().collect();
        let mut present = Vec::new();
        files_under(self.dir, &self.dir.join(&a.id), &mut present);
        present.sort();
        if in_place::interrupted(self.dir, a) {
            // said with the history already
            present.retain(|r| !r.ends_with(in_place::MARK) && *r != format!("{}-journal", a.history));
        }
        for rel in present.iter().filter(|r| !known.contains(r.as_str())) {
            if self.repair && !sound && Path::new(rel).extension().is_some_and(|e| e == "db") {
                self.say(rel, "extra (not in the manifest), kept: it may be the missing history");
                n.problems += 1;
            } else if self.repair && fs::remove_file(manifest::path_in(self.dir, rel)).is_ok() {
                self.say(rel, "extra, removed");
                n.removed += 1;
            } else {
                self.say(rel, "extra (not in the manifest)");
                n.problems += 1;
            }
        }
    }
}
