//! The current history of an account updated in place (spec 002 FR-009, research R12): only the pages that
//! change are written, not the whole history (#288). A mark next to the history says that an update is under
//! way: it is made before the first write and removed after the manifest is saved. An interruption leaves the
//! mark; SQLite rolls back what was not committed, so the history is whole, before or after the update, and
//! the next run records it.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use md5::{Digest, Md5};
use rusqlite::{Connection, OpenFlags};

use super::manifest::{self, AccountEntry};
use super::plan::Plan;
use super::{history, lock, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::base::hash;
use crate::base::sqlite;
use crate::history::Data;

/// The mark of an update under way, in the directory of the account; it holds the name of the history.
pub(super) const MARK: &str = ".history-update";

/// The largest cache whose history is built in memory; a new generation is written for a larger one.
const LARGEST: u64 = 512 << 20;

/// What an update in place did.
pub(super) struct Updated {
    pub(super) built: history::Built,
    pub(super) content: String,
    pub(super) size: u64,
    pub(super) md5: String,
    /// the pages of the history that changed
    pub(super) bytes: u64,
}

/// A history as it is on the disk: its md5 and a hash of each page.
struct Pages {
    md5: String,
    size: u64,
    page: usize,
    hashes: Vec<u64>,
}

impl Pages {
    /// Read through SQLite: closing a file opened beside it would drop the locks of the readers of this process
    /// (the web interface of the service) on POSIX systems.
    fn read(path: &Path) -> Result<Pages> {
        let mut con = sqlite::open_ro(path)?;
        // SQLite has no image of an empty database (a file of 0 bytes), and `serialize` panics on it
        if con.query_row("pragma page_count", [], |r| r.get::<_, i64>(0))? == 0 {
            return fail(format!("{} is empty", path.display()));
        }
        let page: u32 = con.query_row("pragma page_size", [], |r| r.get(0))?;
        let page = usize::try_from(page).unwrap_or(4096);
        let image = con.serialize(rusqlite::MAIN_DB)?;
        Ok(Pages {
            md5: hash::hex(&Md5::digest(&image[..])),
            size: image.len() as u64,
            page,
            hashes: image.chunks(page).map(hash::xxh64).collect(),
        })
    }

    /// The bytes of the pages that are not the same in `before`.
    fn changed_since(&self, before: &Pages) -> u64 {
        let n = self.hashes.iter().enumerate().filter(|&(i, h)| before.hashes.get(i) != Some(h)).count();
        (n * self.page) as u64
    }
}

/// Updates the history of the plan in place. None when a new generation has to be written: the first history,
/// another schema, filter or rules, added sources, a history that is not as the manifest says, one too large, a
/// reader that does not let go of it, or any other failure (nothing is written then; `notes` says why).
pub(super) fn update(dir: &Path, p: &Plan<'_>, filter: &str, notes: &mut Vec<String>) -> Option<Updated> {
    let e = &p.entry;
    let fits = !e.history.is_empty()
        && p.sources.is_empty()
        && e.history_format == history::FORMAT
        && e.schema_version == p.schema
        && e.filter == filter
        && size_of(&p.d.cache.db) <= LARGEST;
    if !fits || !manifest::path_in(dir, &e.history).is_file() {
        return None;
    }
    write(dir, p).unwrap_or_else(|e| {
        let e = e.to_string();
        // a reader that holds the history is no failure
        if !e.contains("database is locked") {
            notes.push(format!(
                "viberdb: account {}: the history could not be updated in place ({e}); it is written anew",
                p.acc.id
            ));
        }
        None
    })
}

fn write(dir: &Path, p: &Plan<'_>) -> Result<Option<Updated>> {
    let path = manifest::path_in(dir, &p.entry.history);
    let before = Pages::read(&path)?;
    if before.size != p.entry.history_size || before.md5 != p.entry.history_md5 {
        // damaged pages would stay and get a new md5
        return Ok(None);
    }
    let data = Data::on(crate::store::cache::in_memory(&p.d.cache)?, Some(&p.acc.id))?;
    let content = data.content_fingerprint_without(&p.skip)?;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let built = history::update(&data.con, &path, (&p.acc.id, now_ms), (&p.forget, &p.skip), || mark(dir, &p.entry));
    let Some(built) = built.inspect_err(|_| unmark_unwritten(dir, &p.entry))? else { return Ok(None) };
    drop(data);
    let after = Pages::read(&path)?;
    Ok(Some(Updated { built, content, bytes: after.changed_since(&before), size: after.size, md5: after.md5 }))
}

fn mark_path(dir: &Path, entry: &AccountEntry) -> PathBuf {
    dir.join(&entry.id).join(MARK)
}

/// The name of the history file of the account.
fn file_name(entry: &AccountEntry) -> &str {
    entry.history.rsplit('/').next().unwrap_or_default()
}

fn mark(dir: &Path, entry: &AccountEntry) -> Result<()> {
    let path = mark_path(dir, entry);
    let mut f = File::create(&path).at(&path)?;
    crate::base::paths::chmod(&path, 0o600).at(&path)?;
    f.write_all(file_name(entry).as_bytes()).and_then(|()| f.sync_all()).at(&path)
}

/// Removes the mark: the manifest says what the history is.
pub(super) fn unmark(dir: &Path, entry: &AccountEntry) {
    let _ = fs::remove_file(mark_path(dir, entry));
}

/// Removes the mark of an update that failed when it left the history as the manifest says.
fn unmark_unwritten(dir: &Path, entry: &AccountEntry) {
    if Pages::read(&manifest::path_in(dir, &entry.history)).is_ok_and(|now| now.md5 == entry.history_md5) {
        unmark(dir, entry);
    }
}

/// Whether an update of the current history of the account was interrupted, or is under way.
pub(super) fn interrupted(dir: &Path, entry: &AccountEntry) -> bool {
    !entry.history.is_empty()
        && fs::read_to_string(mark_path(dir, entry)).is_ok_and(|name| name.is_empty() || name == file_name(entry))
}

/// After an interrupted update SQLite rolls back what was not committed: it does so for a connection that may
/// write, and the readers of a copy may not. The caller holds the lock of DIR.
pub(super) fn roll_back(dir: &Path, entry: &AccountEntry) {
    if !interrupted(dir, entry) {
        return;
    }
    let path = manifest::path_in(dir, &entry.history);
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if let Ok(con) = Connection::open_with_flags(path, flags) {
        let _ = con.query_row("select count(*) from sqlite_master", [], |r| r.get::<_, i64>(0));
    }
}

/// `roll_back` for a reader of the copy, unless an update is under way.
pub(super) fn recover(dir: &Path, entry: &AccountEntry) {
    if interrupted(dir, entry)
        && let Ok(_lock) = lock(dir)
    {
        roll_back(dir, entry);
    }
}

/// After an interrupted update: the entry says what the history is now, and the next run brings it up to the
/// profile again. False when there was none, or the history is damaged. The caller holds the lock of DIR, saves
/// the manifest and removes the mark.
pub(super) fn settle(dir: &Path, entry: &mut AccountEntry) -> bool {
    if !interrupted(dir, entry) {
        return false;
    }
    roll_back(dir, entry);
    // the next run looks at the profile whatever it says
    entry.fingerprint.clear();
    entry.content.clear();
    let path = manifest::path_in(dir, &entry.history);
    let sound = sqlite::open_ro(&path)
        .and_then(|c| Ok(c.query_row("pragma quick_check", [], |r| r.get::<_, String>(0))?))
        .is_ok_and(|s| s == "ok");
    let (true, Ok(held), Ok(now)) = (sound, history::holding(&path), Pages::read(&path)) else { return false };
    entry.history_size = now.size;
    entry.history_md5 = now.md5;
    entry.messages = held.messages;
    entry.deleted = held.deleted;
    true
}
