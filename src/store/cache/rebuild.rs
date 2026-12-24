//! A cache built from scratch: every page of the live database decrypted into a new file that replaces
//! the old one.

use std::fs::{self, File};
use std::io::{BufWriter, Write};

use super::pages::{check_key, patch_header, read_counter};
use super::report::stale;
use super::update::record_deletions;
use super::{Cache, FORMAT, Hooks, Lag, Meta, Source, Sync, SyncReport, now, private_temp, remove_if_there, versions};
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{show, with_suffix};
use crate::store::deletions;
use crate::store::live::{self, Consistent, Snapshot, State, Version, hash_version};
use crate::store::see::{Key, Layout};

/// A cache file built from a snapshot, not yet in place.
struct Built {
    part: tempfile::TempPath,
    layout: Layout,
    encrypted: bool,
    pages: u32,
    wal_frames: usize,
    /// the hashes of the live pages, for a database without nonces
    hashes: Option<Vec<Version>>,
}

/// Builds the cache from scratch into a new file that replaces it. When the live files keep changing,
/// the old cache (if `old` describes a usable one) answers, stale.
pub(super) fn rebuild(
    cache: &Cache,
    src: &Source<'_>,
    old: Option<&Meta>,
    hooks: &mut Hooks<'_>,
) -> Result<SyncReport> {
    let counter = File::open(&cache.db).and_then(|f| read_counter(&f)).map_or(1, |c| c.wrapping_add(1));
    let built = live::read_consistent(src.db, &mut *hooks.pause, |snap| {
        let part = build(cache, snap, src.key, counter);
        (hooks.read)();
        part
    })?;
    let Some(Consistent { value: Built { part, layout, encrypted, pages, wal_frames, hashes }, state, attempts }) =
        built
    else {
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
        encrypted,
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
    versions::save(cache, hashes.as_deref())?;
    meta.state = state;
    meta.syncing = false;
    meta.save(cache)?;
    Ok(report)
}

/// Decrypts every page of the snapshot into a new private file next to the cache; hashes the live pages of a
/// database without nonces.
fn build(cache: &Cache, snap: &Snapshot, key: &Key, counter: u32) -> Result<Built> {
    let layout = snap.layout();
    check_key(snap, key)?;
    let tmp = private_temp(cache, ".part")?;
    let mut out = BufWriter::with_capacity(1 << 20, tmp.as_file());
    let mut page = vec![0u8; layout.page_size];
    let mut hashes = snap.hashed().then(|| Vec::with_capacity(snap.pages() as usize));
    for pgno in 1..=snap.pages() {
        // pages without data (the lock-byte page, a hole) stay zeros
        let data = snap.page(pgno, &mut page)?;
        if let Some(h) = hashes.as_mut() {
            h.push(if data { hash_version(&page) } else { Version::default() });
        }
        if data {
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
    Ok(Built {
        part: tmp.into_temp_path(),
        layout,
        encrypted: snap.encrypted(),
        pages: snap.pages(),
        wal_frames: snap.wal_frames(),
        hashes,
    })
}
