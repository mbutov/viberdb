//! Copies of the cache: `decrypt -o`, the page copy of a backup history, and the fingerprint of a copy.

use std::fs::{self, File};
use std::io;
use std::path::Path;
use std::time::Duration;

use super::{Cache, lock_account, persist};
use crate::base::error::{IoContext, Result};
use crate::base::paths;
use crate::store::live;
use crate::store::see::Layout;

/// Temporary files of `decrypt -o` left by a killed run are removed when they are older than this.
const OLD_PART: Duration = Duration::from_secs(3600);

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
    // by positions on the kept descriptor (`kept`), which other threads read too
    let from = super::kept(&cache.db).at(&cache.db)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut at = 0u64;
    loop {
        let n = crate::store::io::read_up_to(&from, &mut buf, at).at(&cache.db)?;
        if n == 0 {
            break;
        }
        io::Write::write_all(part.as_file_mut(), &buf[..n]).at(part.path())?;
        at += n as u64;
    }
    part.as_file().sync_all().at(part.path())?;
    persist(part.into_temp_path(), out)
}

/// The bytes of an open file from its start, read by positions (the descriptor is shared).
struct Pages<'a> {
    file: &'a File,
    at: u64,
}

impl io::Read for Pages<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = crate::store::io::read_up_to(self.file, buf, self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

/// A copy of the cache in memory, open for writing; nothing is written to a disk. Under the lock of the
/// account, as `copy_to`.
pub fn in_memory(cache: &Cache) -> Result<rusqlite::Connection> {
    let _lock = lock_account(cache)?;
    let file = super::kept(&cache.db).at(&cache.db)?;
    let size = usize::try_from(file.metadata().at(&cache.db)?.len()).unwrap_or(usize::MAX);
    let mut con = rusqlite::Connection::open_in_memory()?;
    con.deserialize_read_exact(rusqlite::MAIN_DB, Pages { file: &file, at: 0 }, size, false)?;
    Ok(con)
}

/// Writes the database `con` holds in memory into the new file `out`, private to the user; it gets its name when
/// it is whole.
pub fn write_out(con: &mut rusqlite::Connection, out: &Path) -> Result<()> {
    let dir = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut part = tempfile::Builder::new().prefix(".viberdb-").suffix(".part").tempfile_in(dir).at(dir)?;
    let _interrupt = crate::base::interrupt::RemoveOnInterrupt::new(part.path());
    paths::chmod(part.path(), 0o600).at(part.path())?;
    let bytes = con.serialize(rusqlite::MAIN_DB)?;
    io::Write::write_all(part.as_file_mut(), &bytes).at(part.path())?;
    part.as_file().sync_all().at(part.path())?;
    persist(part.into_temp_path(), out)
}

/// The fingerprint of the cache of an account, taken under its lock (no sync changes it meanwhile).
pub fn fingerprint(cache: &Cache) -> Result<String> {
    let _lock = lock_account(cache)?;
    let file = super::kept(&cache.db).at(&cache.db)?;
    // a database that is not encrypted may keep 12 spare bytes in a page too: they are no nonces
    let encrypted = cache.load_meta().is_none_or(|m| m.encrypted);
    fingerprint_of(&file, &cache.db, encrypted)
}

/// The fingerprint of a page copy of viber.db (the cache or a copy of it): SHA-256 over the page size,
/// the number of pages and the nonce of every page. A nonce is new with every write of a page, so equal
/// fingerprints mean equal pages (spec 002, research R3); only 12 bytes per page are read. A database
/// without nonces (plain, or SEE with a reserve below 12; spec 016) gives the bytes of its pages instead.
#[cfg(test)]
pub(super) fn fingerprint_file(path: &Path, encrypted: bool) -> Result<String> {
    fingerprint_of(&File::open(path).at(path)?, path, encrypted)
}

/// The fingerprint of the open file of `path`.
fn fingerprint_of(file: &File, path: &Path, encrypted: bool) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut head = [0u8; 100];
    crate::store::io::read_at(file, &mut head, 0).at(path)?;
    let layout =
        Layout::from_header(&head).map_err(|e| crate::base::error::Error::Msg(format!("{}: {e}", path.display())))?;
    let pages = u32::try_from(file.metadata().at(path)?.len() / layout.page_size as u64).unwrap_or(u32::MAX);
    let mut h = Sha256::new();
    h.update((layout.page_size as u64).to_le_bytes());
    h.update(pages.to_le_bytes());
    if encrypted && layout.has_nonce() {
        for nonce in live::read_nonces(file, layout, pages).at(path)? {
            h.update(nonce);
        }
    } else {
        let mut page = vec![0u8; layout.page_size];
        for i in 0..u64::from(pages) {
            crate::store::io::read_at(file, &mut page, i * layout.page_size as u64).at(path)?;
            h.update(&page);
        }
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
