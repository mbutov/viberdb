//! A sync page by page: the pages whose version (nonce or hash) differs from the live ones are written into
//! the cache in place, under an exclusive SQLite lock.

use std::fs::File;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};

use super::pages::{check_key, patch_header, read_counter, read_page, write_at};
use super::rebuild::rebuild;
use super::report::{cache_pages, stale};
use super::{Cache, FORMAT, Hooks, Lag, Meta, Source, Sync, SyncReport, lock_account, now, remove_leftovers, versions};
use crate::base::error::{IoContext, Result};
use crate::base::paths::{self, show};
use crate::store::deletions;
use crate::store::journal;
use crate::store::live::{self, Consistent, Snapshot, State, Version};
use crate::store::see::{Key, Layout, SQLITE_MAGIC};

/// A sync that would keep more changed pages than this in memory builds the cache anew instead.
const MAX_CHANGED_BYTES: usize = 64 << 20;
/// The size and mtime of the live files are trusted to mean "no change" only for files changed this long
/// before the state was taken ("racy git"): a write within one tick of a coarse clock keeps the mtime.
const RACY_SECONDS: i64 = 2;

pub(super) fn sync_with(cache: &Cache, src: &Source<'_>, refresh: bool, hooks: &mut Hooks<'_>) -> Result<SyncReport> {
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
    if plan.hashes.is_some() {
        versions::save(cache, plan.hashes.as_deref())?;
    }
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
pub(super) fn record_deletions(cache: &Cache, gone: Option<Vec<journal::Gone>>) -> Result<u32> {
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
pub(super) fn unchanged_since(meta: &Meta, now: &State) -> bool {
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

/// The pages to write: decrypted, with the reserve of the source.
struct Plan {
    changes: Vec<(u32, Vec<u8>)>,
    pages: u32,
    old_pages: u32,
    wal_frames: usize,
    /// the hashes of the live pages, for a database without nonces
    hashes: Option<Vec<Version>>,
}

/// Compares the versions of the live pages (nonces or hashes) with those the cache was made from and
/// decrypts the pages that differ. None: the cache cannot be brought up to date page by page (another
/// layout, an open database became encrypted or back, no hashes, too many changes).
fn plan(cache: &Cache, meta: &Meta, snap: &Snapshot, key: &Key) -> Result<Option<Plan>> {
    let layout = snap.layout();
    check_key(snap, key)?;
    if layout != meta.layout() || snap.encrypted() != meta.encrypted {
        return Ok(None);
    }
    let file = File::open(&cache.db).at(&cache.db)?;
    let len = file.metadata().at(&cache.db)?.len();
    if len % layout.page_size as u64 != 0 {
        return Ok(None);
    }
    let old_pages = u32::try_from(len / layout.page_size as u64).unwrap_or(u32::MAX);
    let ours = if snap.hashed() {
        match versions::load(&cache.hashes, old_pages) {
            Some(v) => v,
            None => return Ok(None),
        }
    } else {
        live::read_nonces(&file, layout, old_pages).at(&cache.db)?
    };
    let theirs = snap.versions()?;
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
    let hashes = snap.hashed().then_some(theirs);
    Ok(Some(Plan { changes, pages: snap.pages(), old_pages, wal_frames: snap.wal_frames(), hashes }))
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

/// Writes the final metadata of a sync that wrote pages; returns the time of the sync.
fn finish(cache: &Cache, mut meta: Meta, src: &Source<'_>, state: State) -> Result<String> {
    (meta.synced, meta.synced_unix) = now();
    meta.state = state;
    meta.key_scheme = src.scheme.to_string();
    meta.syncing = false;
    meta.save(cache)?;
    Ok(meta.synced)
}
