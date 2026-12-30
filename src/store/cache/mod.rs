//! The cache of an account: a plain SQLite copy of its live database, page for page (research R3-R7).
//!
//! `<cache>/<phone>.db` has the page size and reserve of viber.db; each page holds the decrypted page and
//! the reserve of the source, so its nonce names the version of the source page it was made from. A sync
//! compares these nonces with those of the live pages (WAL or file) and rewrites only the pages that
//! differ. A database without nonces (an open one, an encrypted one with a reserve under 12) has the
//! hashes of its pages in `<phone>.db.pages` instead (versions.rs); a change between an open and an
//! encrypted database, or of the reserve, builds the cache anew (spec 016 FR-009, FR-013). The header of the cache says "rollback journal" (bytes 18-19 = 1), so it opens without
//! -wal/-shm, and its change counter (24-27) grows with every sync that writes, so that readers drop the
//! pages they cached.
//!
//! Next to it: `<phone>.db.json` (metadata, see Meta), `<phone>.lock` (one sync per account at a time) and
//! `<phone>.deleted.db`, the deletion journal (journal.rs): a sync compares the rows of the pages it replaces
//! before and after writing them (deletions.rs) and records the deleted messages there.
//! While pages are written, an SQLite connection holds an exclusive lock on the cache, so readers (other
//! viberdb processes) wait instead of seeing half a sync. A sync that did not finish leaves `syncing` in
//! the metadata, and the next one builds the cache anew.

mod copy;
#[cfg(test)]
mod deletion_tests;
mod meta;
mod pages;
mod rebuild;
mod report;
#[cfg(test)]
mod tests;
mod update;
mod versions;

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

pub use self::copy::{copy_to, fingerprint, in_memory, write_out};
pub use self::meta::Meta;
pub use self::report::{Lag, Sync, SyncReport};
use crate::base::error::{IoContext, Result};
use crate::base::paths;
use crate::store::see::Key;

/// ~/.cache/viberdb, ~/Library/Caches/viberdb on macOS (or $XDG_CACHE_HOME/viberdb).
pub fn default_dir() -> PathBuf {
    paths::cache_dir()
}

/// Version of the cache format; 1 and 2 were the copies exported by viberdb-unsee (other files, no
/// reserve), which are made anew.
pub const FORMAT: i64 = 3;
/// How long a sync waits for readers of the cache to finish; then the previous cache answers.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// The files of the cache of one account.
#[derive(Clone, Debug)]
pub struct Cache {
    pub dir: PathBuf,
    pub id: String,
    /// the copy itself
    pub db: PathBuf,
    pub meta: PathBuf,
    /// the deletion journal
    pub deleted: PathBuf,
    /// the hashes of the live pages, for a database without nonces (versions.rs)
    pub hashes: PathBuf,
    lock: PathBuf,
}

impl Cache {
    pub fn new(dir: &Path, id: &str) -> Cache {
        Cache {
            dir: dir.to_path_buf(),
            id: id.to_string(),
            db: dir.join(format!("{id}.db")),
            meta: dir.join(format!("{id}.db.json")),
            deleted: dir.join(format!("{id}.deleted.db")),
            hashes: dir.join(format!("{id}.db.pages")),
            lock: dir.join(format!("{id}.lock")),
        }
    }

    /// The metadata of the cache, if it is there and readable.
    pub fn load_meta(&self) -> Option<Meta> {
        Meta::from_json(&serde_json::from_str(&fs::read_to_string(&self.meta).ok()?).ok()?)
    }
}

/// The live database to copy and the key that opens it.
pub struct Source<'a> {
    pub db: &'a Path,
    pub key: &'a Key,
    /// the key scheme that gave the key (machine-id, username, explicit), for `info`
    pub scheme: &'a str,
}

/// Brings the cache of an account to the state of the live database: builds it when it is absent,
/// of another format or source, left by an interrupted sync, or when `refresh`; else rewrites only the
/// pages that changed. When the live files keep changing, the cache stays as it was (Sync::Stale); without
/// a cache that is an error.
pub fn sync(cache: &Cache, src: &Source<'_>, refresh: bool) -> Result<SyncReport> {
    update::sync_with(cache, src, refresh, &mut Hooks::default())
}

/// Puts a rebuilt cache (a finished temporary file) in place of the old one.
type Rename<'a> = Box<dyn FnMut(tempfile::TempPath, &Path) -> Result<()> + 'a>;

/// Points where the tests step in.
pub(super) struct Hooks<'a> {
    /// the pause between reads of the live files
    pub(super) pause: Box<dyn FnMut(Duration) + 'a>,
    /// inside a read of the live files, after it read everything (a test changes the files there)
    pub(super) read: Box<dyn FnMut() + 'a>,
    /// after a page was written into the cache (a test reads the cache there, or fails the sync)
    pub(super) written: Box<dyn FnMut(u32) -> Result<()> + 'a>,
    /// how long a sync waits for the readers of the cache
    pub(super) busy: Duration,
    /// puts a rebuilt cache in place of the old one
    pub(super) rename: Rename<'a>,
}

impl Default for Hooks<'_> {
    fn default() -> Self {
        Hooks {
            pause: Box::new(sleep),
            read: Box::new(|| {}),
            written: Box::new(|_| Ok(())),
            busy: BUSY_TIMEOUT,
            rename: Box::new(persist),
        }
    }
}

/// A new file next to the cache, only for its owner from the first byte; deleted unless persisted.
pub(super) fn private_temp(cache: &Cache, suffix: &str) -> Result<tempfile::NamedTempFile> {
    let tmp = tempfile::Builder::new()
        .prefix(&format!(".{}.db.", cache.id))
        .suffix(suffix)
        .tempfile_in(&cache.dir)
        .at(&cache.dir)?;
    paths::chmod(tmp.path(), 0o600).at(tmp.path())?;
    Ok(tmp)
}

/// Temporary files of a sync that was killed (under the lock of the account no other sync has any).
pub(super) fn remove_leftovers(cache: &Cache) {
    let prefix = format!(".{}.db.", cache.id);
    let Ok(entries) = fs::read_dir(&cache.dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && [".part", ".json", ".pages"].iter().any(|s| name.ends_with(s)) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// The descriptor of a cache file this process keeps open until it ends (issue #280). On Unix, closing any
/// descriptor of a file drops every POSIX lock the process holds on it, also the SHARED locks of the SQLite
/// connections other threads read with (the web server answers in threads), and another viberdb could then
/// rewrite pages under a running read. So the raw reads and writes of a sync use this one descriptor, never
/// closed while the file is the cache; a cache built anew (another file under the same name) gets one of its own, and
/// the old one is closed: nobody writes into a file that has no name.
/// Windows has no such locks, and an open file there cannot be replaced: a descriptor of its own each time.
pub(super) fn kept(path: &Path) -> io::Result<std::sync::Arc<File>> {
    let open = || File::options().read(true).write(true).open(path).or_else(|_| File::open(path));
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        type Kept = Vec<(PathBuf, u64, u64, std::sync::Arc<File>)>;
        static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Vec::new());
        let now = fs::metadata(path)?;
        let mut kept = KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((.., f)) = kept.iter().find(|(p, dev, ino, _)| p == path && *dev == now.dev() && *ino == now.ino())
        {
            return Ok(std::sync::Arc::clone(f));
        }
        let f = open()?;
        // the file opened, which may already be another one than the one looked at
        let m = f.metadata()?;
        let f = std::sync::Arc::new(f);
        kept.retain(|(p, ..)| p != path);
        kept.push((path.to_path_buf(), m.dev(), m.ino(), std::sync::Arc::clone(&f)));
        Ok(f)
    }
    #[cfg(not(unix))]
    {
        Ok(std::sync::Arc::new(open()?))
    }
}

/// An exclusive lock on `<cache>/<phone>.lock`, held while the returned file is open.
pub(super) fn lock_account(cache: &Cache) -> Result<File> {
    let f = File::options().create(true).truncate(false).write(true).open(&cache.lock).at(&cache.lock)?;
    paths::chmod(&cache.lock, 0o600).at(&cache.lock)?;
    f.lock().at(&cache.lock)?;
    Ok(f)
}

/// Renames the finished file over `target`. On Windows a file cannot be replaced while another viberdb has
/// it open: wait for it a while.
pub fn persist(mut part: tempfile::TempPath, target: &Path) -> Result<()> {
    for _ in 0..100 {
        match part.persist(target) {
            Ok(()) => return Ok(()),
            Err(e) if e.error.kind() == io::ErrorKind::PermissionDenied => {
                part = e.path;
                sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.error).at(target),
        }
    }
    part.persist(target).map_err(|e| e.error).at(target)
}

pub(super) fn remove_if_there(p: &Path) -> Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).at(p),
        _ => Ok(()),
    }
}

/// Local time as `info` shows it, and the unix time.
pub(super) fn now() -> (String, i64) {
    (chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), chrono::Utc::now().timestamp())
}
