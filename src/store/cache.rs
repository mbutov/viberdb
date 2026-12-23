//! The cache of an account: a plain SQLite copy of its live database, page for page (research R3-R7).
//!
//! `<cache>/<phone>.db` has the page size and reserve of viber.db; each page holds the decrypted page and
//! the reserve of the source, so its nonce names the version of the source page it was made from. A sync
//! compares these nonces with those of the live pages (WAL or file) and rewrites only the pages that
//! differ. The header of the cache says "rollback journal" (bytes 18-19 = 1), so it opens without
//! -wal/-shm, and its change counter (24-27) grows with every sync that writes, so that readers drop the
//! pages they cached.
//!
//! Next to it: `<phone>.db.json` (metadata, see Meta), `<phone>.lock` (one sync per account at a time) and
//! `<phone>.deleted.db`, the deletion journal (journal.rs): a sync compares the rows of the pages it replaces
//! before and after writing them (deletions.rs) and records the deleted messages there.
//! While pages are written, an SQLite connection holds an exclusive lock on the cache, so readers (other
//! viberdb processes) wait instead of seeing half a sync. A sync that did not finish leaves `syncing` in
//! the metadata, and the next one builds the cache anew.

use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use serde_json::{Map, Value};

use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, show, with_suffix};
use crate::store::deletions;
use crate::store::journal;
use crate::store::live::{self, Consistent, Snapshot, State};
use crate::store::see::{Key, Layout, SQLITE_MAGIC};

/// ~/.cache/viberdb, ~/Library/Caches/viberdb on macOS (or $XDG_CACHE_HOME/viberdb).
pub fn default_dir() -> PathBuf {
    match std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
        Some(x) => PathBuf::from(x).join("viberdb"),
        None => crate::base::platform::cache_base().join("viberdb"),
    }
}

/// Version of the cache format; 1 and 2 were the copies exported by viberdb-unsee (other files, no
/// reserve), which are made anew.
pub const FORMAT: i64 = 3;
/// A sync that would keep more changed pages than this in memory builds the cache anew instead.
const MAX_CHANGED_BYTES: usize = 64 << 20;
/// How long a sync waits for readers of the cache to finish; then the previous cache answers.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// The size and mtime of the live files are trusted to mean "no change" only for files changed this long
/// before the state was taken ("racy git"): a write within one tick of a coarse clock keeps the mtime.
const RACY_SECONDS: i64 = 2;
/// Temporary files of `decrypt -o` left by a killed run are removed when they are older than this.
const OLD_PART: Duration = Duration::from_secs(3600);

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

/// `<phone>.db.json`. Written only when a sync changed the cache.
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    pub format: i64,
    /// viber.db the cache is a copy of
    pub source: String,
    /// the live files as of the last sync that wrote
    pub state: State,
    pub key_scheme: String,
    pub page_size: usize,
    pub reserve: usize,
    /// local time of the last sync that wrote, and the same as a unix time
    pub synced: String,
    pub synced_unix: i64,
    /// a sync started writing and did not finish: the cache is built anew
    pub syncing: bool,
}

impl Meta {
    fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), self.format.into());
        m.insert("source".into(), self.source.clone().into());
        m.insert("state".into(), self.state.to_json());
        m.insert("key_scheme".into(), self.key_scheme.clone().into());
        m.insert("page_size".into(), self.page_size.into());
        m.insert("reserve".into(), self.reserve.into());
        m.insert("synced".into(), self.synced.clone().into());
        m.insert("synced_unix".into(), self.synced_unix.into());
        m.insert("syncing".into(), self.syncing.into());
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Option<Meta> {
        let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
        let size = |k: &str| v.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok());
        Some(Meta {
            format: v.get("format")?.as_i64()?,
            source: text("source")?,
            state: State::from_json(v.get("state")?)?,
            key_scheme: text("key_scheme")?,
            page_size: size("page_size")?,
            reserve: size("reserve")?,
            synced: text("synced")?,
            synced_unix: v.get("synced_unix")?.as_i64()?,
            syncing: v.get("syncing")?.as_bool()?,
        })
    }

    fn layout(&self) -> Layout {
        Layout { page_size: self.page_size, reserve: self.reserve }
    }

    /// Written next to the cache through a new file and a rename, so it is never half there (0600).
    fn save(&self, cache: &Cache) -> Result<()> {
        let mut tmp = private_temp(cache, ".json")?;
        tmp.write_all(crate::base::json::json_line(&self.to_json()).as_bytes()).at(tmp.path())?;
        tmp.as_file().sync_all().at(tmp.path())?;
        persist(tmp.into_temp_path(), &cache.meta)
    }
}

/// How the cache relates to the live database after a sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sync {
    /// the sync wrote changes (or built the cache)
    Fresh,
    /// nothing had changed
    Current,
    /// the cache is that of the last sync, the data may lag behind (why: SyncReport::lag)
    Stale,
}

/// Why a sync answered with the previous cache.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lag {
    /// the live files changed during every read
    KeptChanging,
    /// another viberdb kept reading the cache longer than a sync waits
    CacheBusy,
    /// a new cache could not replace the old one: another viberdb has it open (Windows)
    CacheInUse,
}

impl Lag {
    /// The warning for stderr.
    pub fn warning(self) -> &'static str {
        match self {
            Lag::KeptChanging => "Viber kept writing",
            Lag::CacheBusy => "another viberdb kept reading the cache",
            Lag::CacheInUse => "another viberdb has the cache open, it was not replaced",
        }
    }
}

impl Sync {
    pub fn as_str(self) -> &'static str {
        match self {
            Sync::Fresh => "fresh",
            Sync::Current => "current",
            Sync::Stale => "stale",
        }
    }
}

/// What a sync did (data-model.md, SyncReport); for `info` and the tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncReport {
    pub sync: Sync,
    /// the cache was built anew (absent, another format, an interrupted sync, --refresh)
    pub rebuilt: bool,
    /// pages of the cache now
    pub pages: u32,
    /// existing pages written again
    pub rewritten: u32,
    /// pages added at the end
    pub added: u32,
    /// pages cut from the end
    pub cut: u32,
    /// committed frames in the live WAL
    pub wal_frames: usize,
    /// reads of the live files
    pub attempts: u32,
    /// local time of the last sync that saw the live files (now unless stale)
    pub synced: String,
    /// why the previous cache answered (Sync::Stale)
    pub lag: Option<Lag>,
    /// deletions written into the journal (changed call records not counted)
    pub deleted: u32,
}

impl SyncReport {
    #[cfg(test)]
    pub fn stale_for_tests() -> SyncReport {
        SyncReport::new(Sync::Stale, 1, "2026-12-23 12:00:00".into())
    }

    fn new(sync: Sync, pages: u32, synced: String) -> SyncReport {
        SyncReport {
            sync,
            rebuilt: false,
            pages,
            rewritten: 0,
            added: 0,
            cut: 0,
            wal_frames: 0,
            attempts: 0,
            synced,
            lag: None,
            deleted: 0,
        }
    }
}

/// Brings the cache of an account to the state of the live database: builds it when it is absent,
/// of another format or source, left by an interrupted sync, or when `refresh`; else rewrites only the
/// pages that changed. When the live files keep changing, the cache stays as it was (Sync::Stale); without
/// a cache that is an error.
pub fn sync(cache: &Cache, src: &Source<'_>, refresh: bool) -> Result<SyncReport> {
    sync_with(cache, src, refresh, &mut Hooks::default())
}

/// Puts a rebuilt cache (a finished temporary file) in place of the old one.
type Rename<'a> = Box<dyn FnMut(tempfile::TempPath, &Path) -> Result<()> + 'a>;

/// Points where the tests step in.
struct Hooks<'a> {
    /// the pause between reads of the live files
    pause: Box<dyn FnMut(Duration) + 'a>,
    /// inside a read of the live files, after it read everything (a test changes the files there)
    read: Box<dyn FnMut() + 'a>,
    /// after a page was written into the cache (a test reads the cache there, or fails the sync)
    written: Box<dyn FnMut(u32) -> Result<()> + 'a>,
    /// how long a sync waits for the readers of the cache
    busy: Duration,
    /// puts a rebuilt cache in place of the old one
    rename: Rename<'a>,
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

fn sync_with(cache: &Cache, src: &Source<'_>, refresh: bool, hooks: &mut Hooks<'_>) -> Result<SyncReport> {
    paths::create_private_dir(&cache.dir).at(&cache.dir)?;
    let _lock = lock_account(cache)?;
    remove_leftovers(cache);
    let meta = match cache.load_meta().filter(|m| usable(cache, m, src)) {
        Some(m) if !refresh => m,
        old => return rebuild(cache, src, old.as_ref(), hooks),
    };

    if unchanged_since(&meta, &State::of(src.db)) {
        return Ok(SyncReport::new(Sync::Current, cache_pages(cache, &meta)?, now().0));
    }
    let planned = live::read_consistent(src.db, &mut *hooks.pause, |snap| {
        let plan = plan(cache, &meta, snap, src.key);
        (hooks.read)();
        plan
    })?;
    let Some(Consistent { value: plan, state, attempts }) = planned else {
        return Ok(stale(cache, &meta, Lag::KeptChanging));
    };
    let Some(plan) = plan else { return rebuild(cache, src, Some(&meta), hooks) };
    let mut report = SyncReport::new(Sync::Current, plan.pages, now().0);
    report.attempts = attempts;
    report.wal_frames = plan.wal_frames;
    if plan.changes.is_empty() && plan.pages == plan.old_pages {
        return Ok(report); // e.g. a checkpoint of Viber: other files, the same pages; nothing is written
    }
    report.sync = Sync::Fresh;
    report.rewritten = plan.changes.iter().filter(|(pgno, _)| *pgno <= plan.old_pages).count() as u32;
    report.added = plan.pages.saturating_sub(plan.old_pages);
    report.cut = plan.old_pages.saturating_sub(plan.pages);
    // the rows of the pages about to be replaced, read from the cache as it still is (None: unknown)
    let before = rows_before(cache, &meta, &plan).ok();
    let mut meta = meta;
    if !write_changes(cache, &mut meta, &plan, hooks.busy, &mut *hooks.written)? {
        return Ok(stale(cache, &meta, Lag::CacheBusy));
    }
    let gone = before.and_then(|b| deletions::after(&cache.db, &b).ok());
    report.deleted = record_deletions(cache, gone)?;
    report.synced = finish(cache, meta, src, state)?;
    Ok(report)
}

/// The message rows on the old versions of the pages the plan replaces, cuts or frees (deletions.rs).
fn rows_before(cache: &Cache, meta: &Meta, plan: &Plan) -> Result<Vec<deletions::Row>> {
    let file = File::open(&cache.db).at(&cache.db)?;
    let rowids = deletions::candidates(&file, meta.layout(), plan.old_pages, plan.pages, &plan.changes).at(&cache.db)?;
    drop(file);
    deletions::before(&cache.db, &rowids)
}

/// Writes the deletions a sync noticed into the journal, or a gap when they are unknown (None). A journal
/// that cannot be written is started anew (with a gap). Returns how many deletions were written.
fn record_deletions(cache: &Cache, gone: Option<Vec<journal::Gone>>) -> Result<u32> {
    let now_ms = chrono::Utc::now().timestamp_millis();
    let written = match &gone {
        Some(g) => journal::append(&cache.deleted, g, now_ms),
        None => journal::gap(&cache.deleted, now_ms),
    };
    if written.is_err() {
        journal::remove(&cache.deleted);
        journal::gap(&cache.deleted, now_ms)?;
        return Ok(0);
    }
    Ok(gone.map_or(0, |g| g.iter().filter(|g| g.kind != "call").count() as u32))
}

/// The live files are as the metadata recorded them, and that state can be trusted: every file was last
/// changed well before the state was taken, so a later write would have changed its mtime.
fn unchanged_since(meta: &Meta, now: &State) -> bool {
    let limit = (meta.synced_unix - RACY_SECONDS).saturating_mul(1_000_000_000);
    *now == meta.state && [now.db, now.wal].iter().flatten().all(|s| s.mtime_ns < limit)
}

/// The metadata describes a cache of this format and source, finished, and the cache file has its layout.
fn usable(cache: &Cache, meta: &Meta, src: &Source<'_>) -> bool {
    if meta.format != FORMAT || meta.syncing || meta.source != show(src.db) {
        return false;
    }
    let mut head = [0u8; 28];
    let read = File::open(&cache.db).and_then(|f| crate::store::io::read_at(&f, &mut head, 0));
    read.is_ok()
        && &head[..16] == SQLITE_MAGIC
        && Layout::from_header(&head).ok() == Some(meta.layout())
        && head[18..20] == [1, 1]
}

fn cache_pages(cache: &Cache, meta: &Meta) -> Result<u32> {
    let len = fs::metadata(&cache.db).at(&cache.db)?.len();
    Ok(u32::try_from(len / meta.page_size as u64).unwrap_or(u32::MAX))
}

fn stale(cache: &Cache, meta: &Meta, lag: Lag) -> SyncReport {
    let mut report = SyncReport::new(Sync::Stale, cache_pages(cache, meta).unwrap_or(0), meta.synced.clone());
    report.lag = Some(lag);
    if lag == Lag::KeptChanging {
        report.attempts = live::TRIES;
    }
    report
}

/// The pages to write: decrypted, with the reserve of the source.
struct Plan {
    changes: Vec<(u32, Vec<u8>)>,
    pages: u32,
    old_pages: u32,
    wal_frames: usize,
}

/// Compares the nonces of the live pages with those of the cache and decrypts the pages that differ.
/// None: the cache cannot be brought up to date page by page (another layout, too many changes).
fn plan(cache: &Cache, meta: &Meta, snap: &Snapshot, key: &Key) -> Result<Option<Plan>> {
    let layout = snap.layout();
    check_key(snap, key)?;
    if layout != meta.layout() {
        return Ok(None);
    }
    let file = File::open(&cache.db).at(&cache.db)?;
    let len = file.metadata().at(&cache.db)?.len();
    if len % layout.page_size as u64 != 0 {
        return Ok(None);
    }
    let old_pages = u32::try_from(len / layout.page_size as u64).unwrap_or(u32::MAX);
    let ours = live::read_nonces(&file, layout, old_pages).at(&cache.db)?;
    let theirs = snap.nonces()?;
    // the lock-byte page is never written (on Windows its bytes carry the locks of SQLite)
    let changed: Vec<u32> = (1..=snap.pages())
        .filter(|&p| p != layout.lock_page() && ours.get(p as usize - 1) != theirs.get(p as usize - 1))
        .collect();
    if changed.len().saturating_mul(layout.page_size) > MAX_CHANGED_BYTES {
        return Ok(None);
    }
    let mut changes = Vec::with_capacity(changed.len());
    for pgno in changed {
        changes.push((pgno, read_page(snap, key, pgno)?));
    }
    Ok(Some(Plan { changes, pages: snap.pages(), old_pages, wal_frames: snap.wal_frames() }))
}

/// Page `pgno` of the snapshot decrypted; a page without data stays zeros.
fn read_page(snap: &Snapshot, key: &Key, pgno: u32) -> Result<Vec<u8>> {
    let mut page = vec![0u8; snap.layout().page_size];
    if snap.page(pgno, &mut page)? {
        key.decrypt_page(pgno, &mut page, snap.layout())?;
    }
    Ok(page)
}

fn check_key(snap: &Snapshot, key: &Key) -> Result<()> {
    let mut page1 = vec![0u8; snap.layout().page_size];
    snap.page(1, &mut page1)?;
    if !key.opens(&page1, snap.layout()) {
        return fail("the key does not open the database");
    }
    Ok(())
}

/// Writes the planned pages into the cache in place under an exclusive SQLite lock, then the header.
/// `syncing` goes into the metadata only once the lock is held. False: the readers of the cache did not
/// let go within `busy`; nothing was written.
fn write_changes(
    cache: &Cache,
    meta: &mut Meta,
    plan: &Plan,
    busy: Duration,
    written: &mut dyn FnMut(u32) -> Result<()>,
) -> Result<bool> {
    let ps = meta.page_size as u64;
    // Opened before the SQLite connection and closed after it: closing a descriptor of a file drops all
    // POSIX locks of the process on it, so the lock of the connection must not outlive this one.
    let file = File::options().read(true).write(true).open(&cache.db).at(&cache.db)?;
    let con = Connection::open_with_flags(&cache.db, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    con.busy_timeout(busy)?;
    // readers wait for the end of the sync; the connection itself writes nothing (no journal either)
    match con.execute_batch("BEGIN EXCLUSIVE") {
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == rusqlite::ErrorCode::DatabaseBusy => return Ok(false),
        other => other?,
    }
    meta.syncing = true;
    meta.save(cache)?;
    let counter = read_counter(&file).at(&cache.db)?.wrapping_add(1);
    for (pgno, page) in &plan.changes {
        let mut page = page.clone();
        if *pgno == 1 {
            patch_header(&mut page, counter, plan.pages);
        }
        write_at(&file, &page, u64::from(pgno - 1) * ps).at(&cache.db)?;
        written(*pgno)?;
    }
    file.set_len(u64::from(plan.pages) * ps).at(&cache.db)?;
    let mut head = [0u8; 100];
    crate::store::io::read_at(&file, &mut head, 0).at(&cache.db)?;
    patch_header(&mut head, counter, plan.pages);
    write_at(&file, &head, 0).at(&cache.db)?;
    file.sync_all().at(&cache.db)?;
    con.execute_batch("COMMIT")?;
    drop(con);
    drop(file);
    Ok(true)
}

/// Page 1 of the cache: rollback journal instead of WAL (bytes 18-19), the change counter (24-27) and the
/// size in pages (28-31), valid for this counter (92-95).
fn patch_header(page1: &mut [u8], counter: u32, pages: u32) {
    page1[18] = 1;
    page1[19] = 1;
    page1[24..28].copy_from_slice(&counter.to_be_bytes());
    page1[28..32].copy_from_slice(&pages.to_be_bytes());
    page1[92..96].copy_from_slice(&counter.to_be_bytes());
}

fn read_counter(file: &File) -> io::Result<u32> {
    let mut b = [0u8; 4];
    crate::store::io::read_at(file, &mut b, 24)?;
    Ok(u32::from_be_bytes(b))
}

fn write_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    let mut f = file;
    f.seek(SeekFrom::Start(offset))?;
    f.write_all(buf)
}

/// Builds the cache from scratch into a new file that replaces it. When the live files keep changing,
/// the old cache (if `old` describes a usable one) answers, stale.
fn rebuild(cache: &Cache, src: &Source<'_>, old: Option<&Meta>, hooks: &mut Hooks<'_>) -> Result<SyncReport> {
    let counter = File::open(&cache.db).and_then(|f| read_counter(&f)).map_or(1, |c| c.wrapping_add(1));
    let built = live::read_consistent(src.db, &mut *hooks.pause, |snap| {
        let part = build(cache, snap, src.key, counter);
        (hooks.read)();
        part
    })?;
    let Some(Consistent { value: (part, layout, pages, wal_frames), state, attempts }) = built else {
        return match old {
            Some(m) => Ok(stale(cache, m, Lag::KeptChanging)),
            None => fail(format!("{} kept changing while it was read; try again", show(src.db))),
        };
    };
    let (synced, synced_unix) = now();
    let mut meta = Meta {
        format: FORMAT,
        source: show(src.db),
        state: State::default(),
        key_scheme: src.scheme.to_string(),
        page_size: layout.page_size,
        reserve: layout.reserve,
        synced,
        synced_unix,
        syncing: true,
    };
    // a crash between the rename and the final metadata leaves `syncing`: built again next time
    meta.save(cache)?;
    for suffix in ["-journal", "-wal", "-shm"] {
        remove_if_there(&with_suffix(&cache.db, suffix))?;
    }
    // compared with the old cache before it goes (None: no usable old cache, or it could not be read)
    let gone = old.and_then(|_| deletions::compare(&cache.db, &part).ok());
    if let Err(e) = (hooks.rename)(part, &cache.db) {
        // the new copy went with its temporary file; the old one stays as it was
        return match old {
            Some(m) => {
                m.save(cache)?;
                Ok(stale(cache, m, Lag::CacheInUse))
            }
            None => {
                let _ = fs::remove_file(&cache.meta);
                Err(e)
            }
        };
    }
    let mut report = SyncReport::new(Sync::Fresh, pages, meta.synced.clone());
    report.rebuilt = true;
    report.added = pages;
    report.wal_frames = wal_frames;
    report.attempts = attempts;
    report.deleted = record_deletions(cache, gone)?;
    meta.state = state;
    meta.syncing = false;
    meta.save(cache)?;
    Ok(report)
}

/// Decrypts every page of the snapshot into a new private file next to the cache.
fn build(cache: &Cache, snap: &Snapshot, key: &Key, counter: u32) -> Result<(tempfile::TempPath, Layout, u32, usize)> {
    let layout = snap.layout();
    check_key(snap, key)?;
    let tmp = private_temp(cache, ".part")?;
    let mut out = BufWriter::with_capacity(1 << 20, tmp.as_file());
    let mut page = vec![0u8; layout.page_size];
    for pgno in 1..=snap.pages() {
        // pages without data (the lock-byte page, a hole) stay zeros
        if snap.page(pgno, &mut page)? {
            key.decrypt_page(pgno, &mut page, layout)?;
        }
        if pgno == 1 {
            patch_header(&mut page, counter, snap.pages());
        }
        out.write_all(&page).at(tmp.path())?;
    }
    out.flush().at(tmp.path())?;
    drop(out);
    tmp.as_file().sync_all().at(tmp.path())?;
    Ok((tmp.into_temp_path(), layout, snap.pages(), snap.wal_frames()))
}

/// A new file next to the cache, only for its owner from the first byte; deleted unless persisted.
fn private_temp(cache: &Cache, suffix: &str) -> Result<tempfile::NamedTempFile> {
    let tmp = tempfile::Builder::new()
        .prefix(&format!(".{}.db.", cache.id))
        .suffix(suffix)
        .tempfile_in(&cache.dir)
        .at(&cache.dir)?;
    paths::chmod(tmp.path(), 0o600).at(tmp.path())?;
    Ok(tmp)
}

/// Temporary files of a sync that was killed (under the lock of the account no other sync has any).
fn remove_leftovers(cache: &Cache) {
    let prefix = format!(".{}.db.", cache.id);
    let Ok(entries) = fs::read_dir(&cache.dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(&prefix) && (name.ends_with(".part") || name.ends_with(".json")) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// Writes the final metadata of a sync that wrote pages; returns the time of the sync.
fn finish(cache: &Cache, mut meta: Meta, src: &Source<'_>, state: State) -> Result<String> {
    (meta.synced, meta.synced_unix) = now();
    meta.state = state;
    meta.key_scheme = src.scheme.to_string();
    meta.syncing = false;
    meta.save(cache)?;
    Ok(meta.synced)
}

/// `decrypt -o`: the cache copied into `out` through a new file next to it (0600 from the first byte),
/// renamed over `out` when complete. Under the lock of the account, so no sync changes the cache meanwhile.
/// An interruption (Ctrl+C) deletes the temporary file; ones left by a killed run are removed after an hour.
pub fn copy_to(cache: &Cache, out: &Path) -> Result<()> {
    let _lock = lock_account(cache)?;
    let dir = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    remove_old_parts(dir);
    let mut part = tempfile::Builder::new().prefix(".viberdb-").suffix(".part").tempfile_in(dir).at(dir)?;
    let _interrupt = crate::base::interrupt::RemoveOnInterrupt::new(part.path());
    paths::chmod(part.path(), 0o600).at(part.path())?;
    let mut from = File::open(&cache.db).at(&cache.db)?;
    io::copy(&mut from, part.as_file_mut()).at(part.path())?;
    part.as_file().sync_all().at(part.path())?;
    persist(part.into_temp_path(), out)
}

/// The fingerprint of the cache of an account, taken under its lock (no sync changes it meanwhile).
pub fn fingerprint(cache: &Cache) -> Result<String> {
    let _lock = lock_account(cache)?;
    fingerprint_file(&cache.db)
}

/// The fingerprint of a page copy of viber.db (the cache or a copy of it): SHA-256 over the page size,
/// the number of pages and the nonce of every page. A nonce is new with every write of a page, so equal
/// fingerprints mean equal pages (spec 002, research R3); only 12 bytes per page are read.
pub fn fingerprint_file(path: &Path) -> Result<String> {
    use sha2::{Digest, Sha256};
    let file = File::open(path).at(path)?;
    let mut head = [0u8; 100];
    crate::store::io::read_at(&file, &mut head, 0).at(path)?;
    let layout =
        Layout::from_header(&head).map_err(|e| crate::base::error::Error::Msg(format!("{}: {e}", path.display())))?;
    let pages = u32::try_from(file.metadata().at(path)?.len() / layout.page_size as u64).unwrap_or(u32::MAX);
    let mut h = Sha256::new();
    h.update((layout.page_size as u64).to_le_bytes());
    h.update(pages.to_le_bytes());
    for nonce in live::read_nonces(&file, layout, pages).at(path)? {
        h.update(nonce);
    }
    Ok(crate::base::hash::hex(&h.finalize()))
}

/// `.viberdb-*.part` files in `dir` older than OLD_PART: copies of `decrypt -o` that were killed.
fn remove_old_parts(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let old = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok());
        if name.starts_with(".viberdb-") && name.ends_with(".part") && old.is_some_and(|age| age > OLD_PART) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// An exclusive lock on `<cache>/<phone>.lock`, held while the returned file is open.
fn lock_account(cache: &Cache) -> Result<File> {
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

fn remove_if_there(p: &Path) -> Result<()> {
    match fs::remove_file(p) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e).at(p),
        _ => Ok(()),
    }
}

/// Local time as `info` shows it, and the unix time.
fn now() -> (String, i64) {
    (chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), chrono::Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{self, WalWriter};
    use std::collections::BTreeSet;
    use std::time::UNIX_EPOCH;

    /// A live profile with an encrypted viber.db, the plain database it comes from (the reference) and
    /// a cache directory.
    struct Fixture {
        _dir: tempfile::TempDir,
        plain: PathBuf,
        live: PathBuf,
        enc_db: Vec<u8>,
        wal: Option<WalWriter>,
        cache: Cache,
        key: Key,
    }

    const ROWS: &str = "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
        WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300)
        INSERT INTO t SELECT i, printf('%0200d', i) FROM n;";

    fn fixture(page_size: u32) -> Fixture {
        fixture_with(page_size, ROWS)
    }

    fn fixture_with(page_size: u32, sql: &str) -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("plain.db");
        sample::plain_db(&plain, page_size, sql);
        let enc_db = sample::encrypt_db(&fs::read(&plain).unwrap());
        let live = sample::write_live(&dir.path().join("profile"), &enc_db, None);
        let cache = Cache::new(&dir.path().join("cache"), "375000000001");
        Fixture { _dir: dir, plain, live, enc_db, wal: None, cache, key: Key::from_secret(sample::SECRET).unwrap() }
    }

    fn quiet<'a>() -> Hooks<'a> {
        Hooks { pause: Box::new(|_| {}), ..Hooks::default() }
    }

    impl Fixture {
        fn src(&self) -> Source<'_> {
            Source { db: &self.live, key: &self.key, scheme: "machine-id" }
        }

        fn sync(&self) -> SyncReport {
            sync_with(&self.cache, &self.src(), false, &mut quiet()).unwrap()
        }

        /// Viber commits `steps` into its WAL (after a checkpoint of the previous WAL); returns the pages
        /// the committed frames touch.
        fn viber_writes(&mut self, steps: &[&str]) -> usize {
            if let Some(w) = self.wal.take() {
                self.enc_db = w.checkpoint(&self.enc_db);
            }
            let (_, plain_wal) = sample::plain_wal(&self.plain, steps);
            let w = sample::encrypt_wal(&plain_wal);
            sample::write_live(self.live.parent().unwrap(), &self.enc_db, Some(&w.bytes()));
            let last = w.frames.iter().rposition(|f| f.2 != 0).unwrap();
            let touched: BTreeSet<u32> = w.frames[..=last].iter().map(|f| f.0).collect();
            self.wal = Some(w);
            touched.len()
        }

        /// A checkpoint with TRUNCATE: the WAL goes into the file and is gone.
        fn viber_checkpoints(&mut self) {
            if let Some(w) = self.wal.take() {
                self.enc_db = w.checkpoint(&self.enc_db);
            }
            sample::write_live(self.live.parent().unwrap(), &self.enc_db, None);
        }

        /// The cache is a sound SQLite file with the rows of the reference.
        fn check(&self) {
            // opened the usual way (read-write): it stays a rollback journal database, nothing is created
            let con = Connection::open(&self.cache.db).unwrap();
            let ok: String = con.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
            assert_eq!(ok, "ok");
            let mode: String = con.query_row("PRAGMA journal_mode", [], |r| r.get(0)).unwrap();
            assert_eq!(mode, "delete");
            drop(con);
            for suffix in ["-journal", "-wal", "-shm"] {
                assert!(!with_suffix(&self.cache.db, suffix).exists(), "{suffix}");
            }
            let bytes = fs::read(&self.cache.db).unwrap();
            assert_eq!(bytes[18..21], [1, 1, sample::RESERVE as u8], "rollback journal, the reserve of the source");
            assert_eq!(bytes[24..28], bytes[92..96], "the size in the header is valid");
            let pages = (bytes.len() / sample::page_size_of(&bytes)) as u32;
            assert_eq!(bytes[28..32], pages.to_be_bytes());
            assert_eq!(sample::dump(&self.cache.db), sample::dump(&self.plain));
        }

        fn counter(&self) -> u32 {
            read_counter(&File::open(&self.cache.db).unwrap()).unwrap()
        }
    }

    fn set_mtime(path: &Path, secs: u64) {
        let f = File::options().write(true).open(path).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(secs)).unwrap();
    }

    #[test]
    fn builds_the_cache_for_every_page_size() {
        for page_size in [512, 4096, 65536] {
            let f = fixture(page_size);
            let r = f.sync();
            let pages = (fs::metadata(&f.live).unwrap().len() / u64::from(page_size)) as u32;
            assert_eq!((r.sync, r.rebuilt, r.pages, r.added, r.attempts), (Sync::Fresh, true, pages, pages, 1));
            f.check();
            let meta = f.cache.load_meta().unwrap();
            assert_eq!((meta.format, meta.page_size, meta.syncing), (FORMAT, page_size as usize, false));
            assert_eq!((meta.source, meta.key_scheme), (show(&f.live), "machine-id".to_string()));
            assert_eq!(meta.state, State::of(&f.live));
            assert_eq!(f.sync().sync, Sync::Current, "nothing changed");
        }
    }

    #[test]
    fn only_changed_pages_are_written() {
        let mut f = fixture(4096);
        f.sync();
        let counter = f.counter();
        let touched = f.viber_writes(&["UPDATE t SET v = 'changed' WHERE id = 7"]);
        let r = f.sync();
        assert_eq!((r.sync, r.rebuilt, r.added, r.cut), (Sync::Fresh, false, 0, 0));
        assert_eq!(r.rewritten as usize, touched);
        assert!(r.rewritten <= 3 && r.pages > 10, "{r:?}");
        assert!(r.wal_frames >= touched);
        assert!(f.counter() > counter, "readers notice the change");
        f.check();

        // Viber checkpoints: other files, the same pages - nothing is written, not even the metadata
        let meta = fs::read(&f.cache.meta).unwrap();
        let db = fs::read(&f.cache.db).unwrap();
        f.viber_checkpoints();
        let r = f.sync();
        assert_eq!((r.sync, r.rewritten, r.added, r.cut), (Sync::Current, 0, 0, 0));
        assert_eq!((fs::read(&f.cache.meta).unwrap(), fs::read(&f.cache.db).unwrap()), (meta, db));
        f.check();
    }

    #[test]
    fn the_cache_grows_and_shrinks_with_the_wal() {
        let mut f = fixture(1024);
        f.sync();
        let touched = f.viber_writes(&["INSERT INTO t SELECT id + 1000, v FROM t"]);
        let grown = f.sync();
        assert!(grown.added > 0, "{grown:?}");
        assert_eq!((grown.rewritten + grown.added) as usize, touched);
        f.check();

        // VACUUM in WAL mode: the commit is smaller than the file until the checkpoint
        f.viber_writes(&["DELETE FROM t WHERE id > 10", "VACUUM"]);
        assert!(fs::metadata(&f.live).unwrap().len() / 1024 > 20);
        let shrunk = f.sync();
        assert!(shrunk.cut > 0 && shrunk.pages < grown.pages, "{shrunk:?}");
        assert_eq!(fs::metadata(&f.cache.db).unwrap().len(), u64::from(shrunk.pages) * 1024);
        f.check();
    }

    #[test]
    fn an_unfinished_transaction_is_not_seen() {
        let mut f = fixture(4096);
        f.sync();
        f.viber_writes(&["UPDATE t SET v = 'committed' WHERE id = 1"]);
        let mut w = f.wal.take().unwrap();
        let mut garbage = vec![7u8; 4096];
        garbage[..16].copy_from_slice(b"not committed...");
        w.encrypted_frame(2, &garbage, 0);
        sample::write_live(f.live.parent().unwrap(), &f.enc_db, Some(&w.bytes()));
        f.sync();
        f.check();
    }

    #[test]
    fn an_interrupted_sync_builds_the_cache_again() {
        let mut f = fixture(4096);
        f.sync();
        f.viber_writes(&["UPDATE t SET v = 'x' WHERE id < 100"]);
        let mut hooks = quiet();
        hooks.written = Box::new(|_| fail("killed"));
        let err = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap_err();
        assert_eq!(err.to_string(), "killed");
        assert!(f.cache.load_meta().unwrap().syncing);

        let r = f.sync();
        assert_eq!((r.sync, r.rebuilt), (Sync::Fresh, true));
        assert!(!f.cache.load_meta().unwrap().syncing);
        f.check();
    }

    #[test]
    fn readers_wait_for_the_end_of_a_sync() {
        let mut f = fixture(4096);
        f.sync();
        let reader = Connection::open_with_flags(&f.cache.db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let value =
            |con: &Connection| -> String { con.query_row("SELECT v FROM t WHERE id = 50", [], |r| r.get(0)).unwrap() };
        assert_eq!(value(&reader), format!("{:0200}", 50));

        f.viber_writes(&["UPDATE t SET v = 'new' WHERE id < 100"]);
        let mut seen = Vec::new();
        {
            let db = f.cache.db.clone();
            let mut hooks = quiet();
            hooks.written = Box::new(|_| {
                let con = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
                con.busy_timeout(Duration::ZERO)?;
                seen.push(
                    con.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string()),
                );
                Ok(())
            });
            let r = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap();
            assert!(r.rewritten > 1, "{r:?}");
        }
        assert!(!seen.is_empty());
        for s in &seen {
            assert!(s.as_ref().is_err_and(|e| e.contains("locked")), "{s:?}");
        }
        // a connection opened before the sync sees the new pages, not the ones it had cached
        assert_eq!(value(&reader), "new");
        f.check();
    }

    #[test]
    fn stale_cache_when_the_live_files_keep_changing() {
        let mut f = fixture(4096);
        f.sync();
        let before = (fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap());
        f.viber_writes(&["UPDATE t SET v = 'x' WHERE id = 3"]);
        let live = f.live.clone();
        let mut tick = 0;
        let mut hooks = quiet();
        hooks.read = Box::new(|| {
            tick += 1;
            set_mtime(&live, tick);
        });
        let r = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap();
        drop(hooks);
        assert_eq!((r.sync, r.attempts, r.synced.as_str()), (Sync::Stale, live::TRIES, before.1.synced.as_str()));
        assert_eq!((fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap()), before);
        assert_eq!(tick, u64::from(live::TRIES));
    }

    #[test]
    fn without_a_cache_changing_files_are_an_error() {
        let f = fixture(4096);
        let live = f.live.clone();
        let mut tick = 0;
        let mut hooks = quiet();
        hooks.read = Box::new(|| {
            tick += 1;
            set_mtime(&live, tick);
        });
        let err = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap_err().to_string();
        assert!(err.ends_with("viber.db kept changing while it was read; try again"), "{err}");
        assert!(!f.cache.db.exists());
        let left: Vec<_> = fs::read_dir(&f.cache.dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left, ["375000000001.lock"], "no temporary files stay");
    }

    #[test]
    fn refresh_other_format_or_source_build_anew() {
        let f = fixture(4096);
        f.sync();
        let r = sync_with(&f.cache, &f.src(), true, &mut quiet()).unwrap();
        assert!(r.rebuilt);
        f.check();

        let mut meta = f.cache.load_meta().unwrap();
        meta.format = 2;
        meta.save(&f.cache).unwrap();
        assert!(f.sync().rebuilt);

        let mut meta = f.cache.load_meta().unwrap();
        meta.source = "/elsewhere/viber.db".into();
        meta.save(&f.cache).unwrap();
        assert!(f.sync().rebuilt);

        // a copy exported by viberdb-unsee: its metadata has no reserve and another format
        fs::write(&f.cache.meta, r#"{"format":2,"source":"x","exporter":"y"}"#).unwrap();
        assert!(f.sync().rebuilt);
        fs::write(&f.cache.meta, "{").unwrap();
        assert!(f.sync().rebuilt);
        f.check();
    }

    #[test]
    fn a_damaged_cache_is_built_anew() {
        let f = fixture(4096);
        f.sync();
        fs::write(&f.cache.db, b"not a database").unwrap();
        assert!(f.sync().rebuilt, "the same state of the live files, but the cache is broken");
        f.check();
    }

    #[test]
    fn wrong_key_is_an_error() {
        let f = fixture(4096);
        let key = Key::from_secret(b"aes128:other").unwrap();
        let src = Source { db: &f.live, key: &key, scheme: "username" };
        let err = sync_with(&f.cache, &src, false, &mut quiet()).unwrap_err().to_string();
        assert_eq!(err, "the key does not open the database");
        assert!(!f.cache.db.exists());
    }

    #[test]
    fn leftovers_of_a_killed_sync_are_removed() {
        let f = fixture(4096);
        fs::create_dir_all(&f.cache.dir).unwrap();
        let part = f.cache.dir.join(".375000000001.db.abc123.part");
        fs::write(&part, b"half a history").unwrap();
        f.sync();
        assert!(!part.exists());
        // also before a sync that writes nothing
        fs::write(&part, b"half a history").unwrap();
        assert_eq!(f.sync().sync, Sync::Current);
        assert!(!part.exists());
    }

    #[test]
    fn the_lock_byte_page_is_never_written() {
        // the lock-byte page moved to page 50 (only in this thread): it is read as zeros, never decrypted,
        // and stays zeros in the cache
        crate::store::see::TEST_PENDING_BYTE.with(|c| c.set(49 * 512));
        let mut f = fixture(512);
        let lock = Layout { page_size: 512, reserve: 12 }.lock_page();
        let page_of =
            |db: &Path, pgno: u32| fs::read(db).unwrap()[(pgno as usize - 1) * 512..pgno as usize * 512].to_vec();
        let r = f.sync();
        assert!(r.rebuilt && r.pages > lock, "{r:?}");
        assert!(page_of(&f.cache.db, lock).iter().all(|&b| b == 0));
        f.viber_writes(&["UPDATE t SET v = 'changed everywhere'"]);
        let r = f.sync();
        assert!(!r.rebuilt && r.rewritten > 10, "{r:?}");
        assert!(page_of(&f.cache.db, lock).iter().all(|&b| b == 0));
        assert_ne!(page_of(&f.cache.db, lock + 1), vec![0u8; 512]);
        crate::store::see::TEST_PENDING_BYTE.with(|c| c.set(0x4000_0000));
    }

    #[test]
    fn a_long_reader_makes_a_stale_answer_not_a_broken_cache() {
        let mut f = fixture(4096);
        f.sync();
        let before = (fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap());
        f.viber_writes(&["UPDATE t SET v = 'x' WHERE id < 50"]);
        let reader = Connection::open_with_flags(&f.cache.db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        reader.execute_batch("BEGIN").unwrap();
        let n: i64 = reader.query_row("SELECT count(*) FROM t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 300);
        let mut hooks = quiet();
        hooks.busy = Duration::from_millis(50);
        let r = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap();
        assert_eq!((r.sync, r.lag), (Sync::Stale, Some(Lag::CacheBusy)));
        assert_eq!((fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap()), before, "not marked syncing");
        reader.execute_batch("COMMIT").unwrap();
        drop(reader);
        assert_eq!(f.sync().sync, Sync::Fresh);
        f.check();
    }

    #[test]
    fn a_cache_that_cannot_be_replaced_stays() {
        let f = fixture(4096);
        let in_use = |_: tempfile::TempPath, _: &Path| -> Result<()> { fail("the cache is open elsewhere") };
        // without a previous cache: the error
        let mut hooks = quiet();
        hooks.rename = Box::new(in_use);
        let err = sync_with(&f.cache, &f.src(), false, &mut hooks).unwrap_err();
        assert_eq!(err.to_string(), "the cache is open elsewhere");
        assert!(f.cache.load_meta().is_none());
        // with one: it answers, as it was
        f.sync();
        let before = (fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap());
        let mut hooks = quiet();
        hooks.rename = Box::new(in_use);
        let r = sync_with(&f.cache, &f.src(), true, &mut hooks).unwrap();
        assert_eq!((r.sync, r.lag), (Sync::Stale, Some(Lag::CacheInUse)));
        assert_eq!((fs::read(&f.cache.db).unwrap(), f.cache.load_meta().unwrap()), before);
        let left: Vec<_> = fs::read_dir(&f.cache.dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(left.iter().all(|n| !n.to_string_lossy().ends_with(".part")), "{left:?}");
    }

    #[test]
    fn size_and_mtime_are_trusted_only_for_files_changed_long_before() {
        let meta_state = State { db: Some(live::Stamp { len: 4096, mtime_ns: 1_000_000_000_000 }), ..State::default() };
        let meta = |synced_unix| Meta {
            format: FORMAT,
            source: String::new(),
            state: meta_state.clone(),
            key_scheme: String::new(),
            page_size: 4096,
            reserve: 12,
            synced: String::new(),
            synced_unix,
            syncing: false,
        };
        assert!(unchanged_since(&meta(1_000 + 10), &meta_state), "changed 10 s before the sync");
        assert!(!unchanged_since(&meta(1_000 + 1), &meta_state), "within the racy window");
        let mut other = meta_state.clone();
        other.wal = Some(live::Stamp { len: 32, mtime_ns: 0 });
        assert!(!unchanged_since(&meta(2_000), &other));

        // a live file changed just before the sync: the next sync compares the nonces (reads), an older
        // one is trusted without reading
        let f = fixture(4096);
        f.sync();
        assert_eq!(f.sync().attempts, 1, "read again: the file is too recent to trust its mtime");
        set_mtime(&f.live, 1_000);
        f.sync(); // the state with the old mtime goes into the metadata only with a write
        let mut m = f.cache.load_meta().unwrap();
        m.state = State::of(&f.live);
        m.save(&f.cache).unwrap();
        assert_eq!(f.sync().attempts, 0, "trusted: nothing read");
    }

    #[test]
    fn the_fingerprint_follows_the_pages() {
        let mut f = fixture(4096);
        f.sync();
        let first = fingerprint(&f.cache).unwrap();
        let copy = f.cache.dir.join("copy.db");
        copy_to(&f.cache, &copy).unwrap();
        assert_eq!(fingerprint_file(&copy).unwrap(), first, "a copy has the pages of the cache");
        f.viber_checkpoints();
        f.sync();
        assert_eq!(fingerprint(&f.cache).unwrap(), first, "other files, the same pages");
        f.viber_writes(&["UPDATE t SET v = 'x' WHERE id = 3"]);
        f.sync();
        assert_ne!(fingerprint(&f.cache).unwrap(), first);
    }

    #[cfg(unix)]
    #[test]
    fn the_files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let f = fixture(4096);
        f.sync();
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&f.cache.dir), 0o700);
        for p in [&f.cache.db, &f.cache.meta, &f.cache.lock, &f.cache.deleted] {
            assert_eq!(mode(p), 0o600, "{}", p.display());
        }
    }

    // --- deletions (spec 013) --------------------------------------------------------------------------

    /// A chat with Alice (10) and a group (20, "Club"), 600 messages alternating between them; message 2 is
    /// a pin. `merged`: the 29.x layout, else 27.x (Events + Messages).
    fn viber_history(merged: bool) -> String {
        let common = "create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Flags INT);
            create table ChatRelation(ChatID INT, ContactID INT);
            insert into ChatInfo values (10, '', 0), (20, 'Club', 4);
            insert into ChatRelation values (10, 1), (10, 2), (20, 1), (20, 2), (20, 3);";
        let n = "with recursive n(i) as (select 1 union all select i + 1 from n where i < 600)";
        let chat = "case when i % 2 = 1 then 10 else 20 end";
        let code = "case when i = 2 then 15 else 1 end";
        if merged {
            format!(
                "{common}
                create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT,
                    ChatID INT, ContactID INT, Token INT, MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                    ThumbnailPath TEXT);
                create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, ChatID INT,
                    ContactID INT, Token INT, MessageToken INT);
                {n} insert into Events select i, 1765000000000 + i * 1000, 0, {chat}, 2, 1000000 + i, {code},
                    printf('message %d %0100d', i, i), null, '', '' from n;"
            )
        } else {
            format!(
                "{common}
                create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT,
                    Type INT, ChatID INT, ContactID INT, Token INT);
                create table Messages(EventID INTEGER PRIMARY KEY, Type INT, Body TEXT, Info TEXT,
                    PayloadPath TEXT, ThumbnailPath TEXT);
                {n} insert into Events select i, 1765000000000 + i * 1000, 0, 0, {chat}, 2, 1000000 + i from n;
                {n} insert into Messages select i, {code}, printf('message %d %0100d', i, i), null, '', '' from n;"
            )
        }
    }

    /// SQL of Viber deleting messages `which` (a condition on EventID) for oneself.
    fn delete_for_me(merged: bool, which: &str) -> String {
        if merged {
            format!("delete from Events where {which}")
        } else {
            format!(
                "delete from Messages where EventID in (select EventID from Events where {which});
                     delete from Events where {which}"
            )
        }
    }

    fn delete_for_everyone(merged: bool, id: i64) -> String {
        if merged {
            format!("update Events set MessageType = 72, Body = null where EventID = {id}")
        } else {
            format!("update Messages set Type = 72, Body = null where EventID = {id}")
        }
    }

    /// The deletions of the journal after the first build: (kind, event id).
    fn journal(f: &Fixture) -> Vec<(String, Option<i64>)> {
        let j = journal::Journal::open(&f.cache.deleted).unwrap().unwrap();
        j.after(0, None).unwrap().into_iter().map(|e| (e.kind, e.event_id)).collect()
    }

    fn layouts() -> [(&'static str, bool); 2] {
        [("27.x", false), ("29.x", true)]
    }

    #[test]
    fn a_sync_notices_deletions_for_oneself_and_for_everyone() {
        for (name, merged) in layouts() {
            let mut f = fixture_with(4096, &viber_history(merged));
            assert!(f.sync().rebuilt);
            assert_eq!(journal(&f), [("gap".to_string(), None)], "{name}: the first build is a gap");
            // an old message for oneself, a new one for everyone, and a new message
            let steps = [
                delete_for_me(merged, "EventID = 3"),
                delete_for_everyone(merged, 597),
                delete_for_me(merged, "EventID = 600"),
            ];
            f.viber_writes(&steps.iter().map(String::as_str).collect::<Vec<_>>());
            let r = f.sync();
            assert_eq!((r.sync, r.rebuilt, r.deleted), (Sync::Fresh, false, 3), "{name}: {r:?}");
            assert!(r.rewritten <= 6, "{name}: only the pages of the rows: {r:?}");
            let got = journal(&f);
            assert_eq!(
                got[1..],
                [("me".into(), Some(3)), ("everyone".into(), Some(597)), ("me".into(), Some(600))],
                "{name}"
            );
            f.check();

            // nothing changed, or a checkpoint: the journal is not written
            let before =
                (fs::read(&f.cache.deleted).unwrap(), fs::metadata(&f.cache.deleted).unwrap().modified().unwrap());
            assert_eq!(f.sync().deleted, 0);
            f.viber_checkpoints();
            assert_eq!(f.sync().sync, Sync::Current);
            // a new message: pages change, but nothing was deleted
            let new = if merged {
                "insert into Events(TimeStamp, ChatID, Token, MessageType, Body) values (1766000000000, 10, 9, 1, 'new')"
            } else {
                "insert into Events(TimeStamp, Type, ChatID, Token) values (1766000000000, 0, 10, 9)"
            };
            f.viber_writes(&[new]);
            assert_eq!((f.sync().sync, f.sync().deleted), (Sync::Fresh, 0));
            let after =
                (fs::read(&f.cache.deleted).unwrap(), fs::metadata(&f.cache.deleted).unwrap().modified().unwrap());
            assert_eq!(before, after, "{name}: no deletion, no write");
        }
    }

    #[test]
    fn rows_of_freed_and_cut_pages_count() {
        for (name, merged) in layouts() {
            let mut f = fixture_with(1024, &viber_history(merged));
            f.sync();
            // a long run of messages: whole leaf pages go to the free list without being written
            f.viber_writes(&[&delete_for_me(merged, "EventID between 100 and 400")]);
            assert_eq!(f.sync().deleted, 301, "{name}");
            f.check();
            // VACUUM: the file shrinks, rows move; another deletion among them
            f.viber_writes(&[&delete_for_me(merged, "EventID = 41"), "VACUUM"]);
            let r = f.sync();
            assert!(r.cut > 0, "{name}: {r:?}");
            assert_eq!(r.deleted, 1, "{name}");
            assert_eq!(journal(&f).last().unwrap(), &("me".to_string(), Some(41)));
            f.check();
        }
    }

    #[test]
    fn a_community_cleaned_by_viber_is_no_deletion() {
        for (name, merged) in layouts() {
            let mut f = fixture_with(4096, &viber_history(merged));
            f.sync();
            // Viber keeps the last 150 messages of the group (and its old pin, message 2)
            f.viber_writes(&[&delete_for_me(merged, "ChatID = 20 and EventID between 3 and 300")]);
            assert_eq!(f.sync().deleted, 0, "{name}: older than the oldest one left");
            // within what is left it is a deletion; in a direct chat always
            f.viber_writes(&[&delete_for_me(merged, "EventID in (500, 1, 5)")]);
            assert_eq!(f.sync().deleted, 3, "{name}");
            // a group with fewer than 100 messages left: cleared, not cleaned
            f.viber_writes(&[&delete_for_me(merged, "ChatID = 20 and EventID between 302 and 560")]);
            assert_eq!(f.sync().deleted, 129, "{name}");
        }
    }

    #[test]
    fn a_rebuild_compares_with_the_old_cache_or_leaves_a_gap() {
        for (name, merged) in layouts() {
            let mut f = fixture_with(4096, &viber_history(merged));
            f.sync();
            f.viber_writes(&[&delete_for_me(merged, "EventID = 9")]);
            let r = sync_with(&f.cache, &f.src(), true, &mut quiet()).unwrap();
            assert_eq!((r.rebuilt, r.deleted), (true, 1), "{name}: compared with the old cache");
            assert_eq!(journal(&f).last().unwrap(), &("me".to_string(), Some(9)));

            // an interrupted sync: the old cache cannot be trusted, a gap
            f.viber_writes(&[&delete_for_me(merged, "EventID = 11")]);
            let mut hooks = quiet();
            hooks.written = Box::new(|_| fail("killed"));
            assert!(sync_with(&f.cache, &f.src(), false, &mut hooks).is_err());
            let r = f.sync();
            assert_eq!((r.rebuilt, r.deleted), (true, 0), "{name}");
            assert_eq!(journal(&f).last().unwrap(), &("gap".to_string(), None), "{name}");
            f.check();
        }
    }

    #[test]
    fn a_damaged_journal_starts_anew() {
        let mut f = fixture_with(4096, &viber_history(true));
        f.sync();
        fs::write(&f.cache.deleted, b"not a database").unwrap();
        f.viber_writes(&[&delete_for_me(true, "EventID = 9")]);
        assert_eq!(f.sync().deleted, 0);
        assert_eq!(journal(&f), [("gap".to_string(), None)]);
    }
}
