//! `backup --check [--repair] DIR` (spec 002 FR-019, research R9).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::Map;

use super::files::copy_file;
use super::{Outcome, lock, manifest};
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

/// Whether SQLite finds the history sound.
fn history_sound(path: &Path) -> bool {
    let ok = sqlite::open_ro(path).and_then(|c| Ok(c.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))?));
    ok.is_ok_and(|s| s == "ok")
}

/// `backup --check [--repair] DIR` (FR-019, research R9): the histories, the files of the manifest and
/// the files that are not in it. Problems go to stderr as paths inside the copy, without any text of
/// the history.
#[expect(clippy::too_many_lines, reason = "002 code: split when it is changed next (spec 015, open)")]
pub fn check(dir: &Path, repair: bool) -> Result<Outcome> {
    let dir = abspath(dir);
    let m = manifest::load(&dir)?;
    let _lock = lock(&dir)?;
    let mut rows = Vec::new();
    let mut failed = false;
    let mut notes = Vec::new();
    let mut say = |rel: &str, what: &str| notes.push(format!("{rel}: {what}"));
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
    Ok(Outcome { rows, notes, failed })
}
