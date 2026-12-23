//! What a sync did and how the cache relates to the live database after it.

use std::fs;

use super::{Cache, Meta};
use crate::base::error::{IoContext, Result};
use crate::store::live;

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

    pub(super) fn new(sync: Sync, pages: u32, synced: String) -> SyncReport {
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

pub(super) fn cache_pages(cache: &Cache, meta: &Meta) -> Result<u32> {
    let len = fs::metadata(&cache.db).at(&cache.db)?.len();
    Ok(u32::try_from(len / meta.page_size as u64).unwrap_or(u32::MAX))
}

pub(super) fn stale(cache: &Cache, meta: &Meta, lag: Lag) -> SyncReport {
    let mut report = SyncReport::new(Sync::Stale, cache_pages(cache, meta).unwrap_or(0), meta.synced.clone());
    report.lag = Some(lag);
    if lag == Lag::KeptChanging {
        report.attempts = live::TRIES;
    }
    report
}
