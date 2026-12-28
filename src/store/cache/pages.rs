//! Pages of the cache: decrypted from a snapshot of the live files, and the header of page 1.

use std::fs::File;
use std::io;

use crate::base::error::{Result, fail};
use crate::store::live::Snapshot;
use crate::store::see::Key;

/// Page `pgno` of the snapshot decrypted; a page without data stays zeros.
pub(super) fn read_page(snap: &Snapshot, key: &Key, pgno: u32) -> Result<Vec<u8>> {
    let mut page = vec![0u8; snap.layout().page_size];
    if snap.page(pgno, &mut page)? {
        key.decrypt_page(pgno, &mut page, snap.layout())?;
    }
    Ok(page)
}

pub(super) fn check_key(snap: &Snapshot, key: &Key) -> Result<()> {
    let mut page1 = vec![0u8; snap.layout().page_size];
    snap.page(1, &mut page1)?;
    if !key.opens(&page1, snap.layout()) {
        return fail("the key does not open the database");
    }
    Ok(())
}

/// Page 1 of the cache: rollback journal instead of WAL (bytes 18-19), the change counter (24-27) and the
/// size in pages (28-31), valid for this counter (92-95).
pub(super) fn patch_header(page1: &mut [u8], counter: u32, pages: u32) {
    page1[18] = 1;
    page1[19] = 1;
    page1[24..28].copy_from_slice(&counter.to_be_bytes());
    page1[28..32].copy_from_slice(&pages.to_be_bytes());
    page1[92..96].copy_from_slice(&counter.to_be_bytes());
}

pub(super) fn read_counter(file: &File) -> io::Result<u32> {
    let mut b = [0u8; 4];
    crate::store::io::read_at(file, &mut b, 24)?;
    Ok(u32::from_be_bytes(b))
}

/// Writes `buf` at `offset` by position, not by the shared file position (the descriptor is kept and shared).
pub(super) fn write_at(file: &File, buf: &[u8], offset: u64) -> io::Result<()> {
    let mut done = 0;
    while done < buf.len() {
        #[cfg(unix)]
        let n = std::os::unix::fs::FileExt::write_at(file, &buf[done..], offset + done as u64)?;
        #[cfg(windows)]
        let n = std::os::windows::fs::FileExt::seek_write(file, &buf[done..], offset + done as u64)?;
        if n == 0 {
            return Err(io::Error::from(io::ErrorKind::WriteZero));
        }
        done += n;
    }
    Ok(())
}
