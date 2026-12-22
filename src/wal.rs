//! The WAL journal of a database (https://sqlite.org/fileformat2.html#walformat), read as SQLite recovers
//! it: frames with the salt of the header and a running checksum, up to the last commit.
//!
//! Under SEE the headers stay in the clear and the pages in the frames are encrypted like those of the
//! database file; the checksums cover the encrypted bytes, so frames are checked before decryption.

use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use crate::error::{Result, fail};

pub const HEADER_LEN: usize = 32;
pub const FRAME_HEADER_LEN: usize = 24;
/// Magic with the checksums in little-endian words; +1 for big-endian ones.
pub const MAGIC_LE: u32 = 0x377f_0682;
pub const MAGIC_BE: u32 = 0x377f_0683;
pub const VERSION: u32 = 3_007_000;

/// The committed state of a WAL journal: the last committed version of each page.
#[derive(Debug, Default)]
pub struct Wal {
    data: Vec<u8>,
    page_size: usize,
    /// page number -> offset of its last committed page in `data`
    latest: HashMap<u32, usize>,
    db_pages: Option<u32>,
    frames: usize,
    commits: usize,
    /// the first bytes of the file as read (up to the header length), valid or not
    head: Vec<u8>,
    /// where the valid frames end, for a journal with a valid header
    chain: Option<Chain>,
}

/// The end of the valid frames: the next frame continues the checksum from here.
#[derive(Debug, Clone, Copy)]
struct Chain {
    salt: (u32, u32),
    big_endian: bool,
    /// offset after the last valid frame
    end: usize,
    sum: (u32, u32),
}

impl Wal {
    /// Reads a journal for a database of `page_size`. A file too short for a header, with another magic,
    /// an invalid page size or a header checksum that does not match counts as empty, as for SQLite.
    pub fn parse(data: Vec<u8>, page_size: usize) -> Result<Wal> {
        let head = data[..data.len().min(HEADER_LEN)].to_vec();
        let empty = Wal { page_size, head, ..Wal::default() };
        if data.len() < HEADER_LEN {
            return Ok(empty);
        }
        let magic = be32(&data, 0);
        if magic != MAGIC_LE && magic != MAGIC_BE {
            return Ok(empty);
        }
        let big_endian = magic == MAGIC_BE;
        let version = be32(&data, 4);
        let wal_page_size = be32(&data, 8) as usize;
        if !(512..=65536).contains(&wal_page_size) || !wal_page_size.is_power_of_two() {
            return Ok(empty);
        }
        let mut sum = checksum(&data[..24], (0, 0), big_endian);
        if sum != (be32(&data, 24), be32(&data, 28)) {
            return Ok(empty);
        }
        if version != VERSION {
            return fail(format!("unsupported WAL version {version}"));
        }
        if wal_page_size != page_size {
            return fail(format!("WAL page size {wal_page_size} differs from the database page size {page_size}"));
        }
        let salt = (be32(&data, 16), be32(&data, 20));

        let frame_len = FRAME_HEADER_LEN + page_size;
        let mut wal = empty;
        let mut pending: Vec<(u32, usize)> = Vec::new();
        let mut off = HEADER_LEN;
        while off + frame_len <= data.len() {
            let pgno = be32(&data, off);
            let commit = be32(&data, off + 4);
            if pgno == 0 || (be32(&data, off + 8), be32(&data, off + 12)) != salt {
                break; // a frame of an earlier generation of the journal, or none at all
            }
            sum = checksum(&data[off..off + 8], sum, big_endian);
            sum = checksum(&data[off + FRAME_HEADER_LEN..off + frame_len], sum, big_endian);
            if sum != (be32(&data, off + 16), be32(&data, off + 20)) {
                break; // a torn or damaged frame ends the journal
            }
            pending.push((pgno, off + FRAME_HEADER_LEN));
            if commit != 0 {
                wal.frames += pending.len();
                wal.latest.extend(pending.drain(..));
                wal.db_pages = Some(commit);
                wal.commits += 1;
            }
            off += frame_len;
        }
        wal.chain = Some(Chain { salt, big_endian, end: off, sum });
        wal.data = data;
        Ok(wal)
    }

    /// The journal at `path` is still the one this was read from: the same header, and no valid frame
    /// after the last one read. A writer can rewrite the header (a new generation) or add frames over old
    /// ones without changing the size of the file, and within one tick of a coarse mtime.
    pub fn still_on_disk(&self, path: &Path) -> bool {
        let Ok(file) = File::open(path) else { return self.head.is_empty() };
        let mut head = vec![0u8; HEADER_LEN];
        let n = read_some(&file, &mut head, 0);
        if head[..n] != self.head[..] {
            return false;
        }
        let Some(c) = self.chain else { return true };
        let frame_len = FRAME_HEADER_LEN + self.page_size;
        let mut frame = vec![0u8; frame_len];
        if read_some(&file, &mut frame, c.end as u64) < frame_len {
            return true; // no whole frame after the last one: nothing was added
        }
        if be32(&frame, 0) == 0 || (be32(&frame, 8), be32(&frame, 12)) != c.salt {
            return true;
        }
        let sum = checksum(&frame[..8], c.sum, c.big_endian);
        let sum = checksum(&frame[FRAME_HEADER_LEN..], sum, c.big_endian);
        sum != (be32(&frame, 16), be32(&frame, 20))
    }

    /// The last committed version of a page (encrypted), if the journal has one.
    pub fn page(&self, pgno: u32) -> Option<&[u8]> {
        self.latest.get(&pgno).map(|&off| &self.data[off..off + self.page_size])
    }

    /// Size of the database in pages after the last commit; None without commits.
    pub fn db_pages(&self) -> Option<u32> {
        self.db_pages
    }

    /// Frames of the committed transactions.
    pub fn frames(&self) -> usize {
        self.frames
    }

    #[cfg(test)]
    pub fn commits(&self) -> usize {
        self.commits
    }
}

/// Reads up to `buf.len()` bytes at `offset`; returns how many there were.
fn read_some(file: &File, buf: &mut [u8], offset: u64) -> usize {
    let mut done = 0;
    while done < buf.len() {
        match crate::live::read_at_most(file, &mut buf[done..], offset + done as u64) {
            Ok(0) | Err(_) => break,
            Ok(n) => done += n,
        }
    }
    done
}

pub fn be32(data: &[u8], off: usize) -> u32 {
    u32::from_be_bytes([data[off], data[off + 1], data[off + 2], data[off + 3]])
}

/// The WAL checksum of `data` (a multiple of 8 bytes) continued from `sum`.
pub fn checksum(data: &[u8], sum: (u32, u32), big_endian: bool) -> (u32, u32) {
    let word = |b: &[u8]| {
        let b = [b[0], b[1], b[2], b[3]];
        if big_endian { u32::from_be_bytes(b) } else { u32::from_le_bytes(b) }
    };
    let (mut s0, mut s1) = sum;
    for pair in data.as_chunks::<8>().0 {
        s0 = s0.wrapping_add(word(&pair[..4])).wrapping_add(s1);
        s1 = s1.wrapping_add(word(&pair[4..])).wrapping_add(s0);
    }
    (s0, s1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::WalWriter;

    const PS: usize = 512;

    fn page(fill: u8) -> Vec<u8> {
        vec![fill; PS]
    }

    /// Transactions of (page number, fill byte); the last frame of each carries the size after commit.
    fn journal(big_endian: bool, salt: (u32, u32), txs: &[(&[(u32, u8)], u32)]) -> WalWriter {
        let mut w = WalWriter::new(PS, salt, big_endian);
        for (frames, size) in txs {
            for (i, (pgno, fill)) in frames.iter().enumerate() {
                let commit = if i + 1 == frames.len() { *size } else { 0 };
                w.frame(*pgno, &page(*fill), commit);
            }
        }
        w
    }

    fn fill_of(wal: &Wal, pgno: u32) -> Option<u8> {
        wal.page(pgno).map(|p| p[0])
    }

    #[test]
    fn several_transactions_last_version_wins() {
        for big_endian in [false, true] {
            let w = journal(big_endian, (7, 9), &[(&[(1, 1), (2, 2)], 2), (&[(2, 3), (3, 4)], 3), (&[(2, 5)], 3)]);
            let wal = Wal::parse(w.bytes(), PS).unwrap();
            assert_eq!((fill_of(&wal, 1), fill_of(&wal, 2), fill_of(&wal, 3)), (Some(1), Some(5), Some(4)));
            assert_eq!((wal.db_pages(), wal.frames(), wal.commits()), (Some(3), 5, 3));
            assert_eq!(fill_of(&wal, 4), None);
        }
    }

    #[test]
    fn unfinished_tail_is_not_seen() {
        let mut w = journal(false, (1, 2), &[(&[(1, 1), (2, 2)], 2)]);
        w.frame(2, &page(9), 0);
        w.frame(5, &page(9), 0);
        let wal = Wal::parse(w.bytes(), PS).unwrap();
        assert_eq!((fill_of(&wal, 2), fill_of(&wal, 5), wal.db_pages(), wal.frames()), (Some(2), None, Some(2), 2));
    }

    #[test]
    fn frames_of_an_earlier_generation_are_not_applied() {
        // the journal was restarted after a checkpoint: a new salt, then one transaction over the old frames
        let old = journal(false, (1, 2), &[(&[(1, 1), (2, 2), (3, 3)], 3), (&[(4, 4)], 4)]).bytes();
        let new = journal(false, (2, 77), &[(&[(1, 8)], 3)]).bytes();
        let mut data = old.clone();
        data[..new.len()].copy_from_slice(&new);
        let wal = Wal::parse(data, PS).unwrap();
        assert_eq!((fill_of(&wal, 1), fill_of(&wal, 2), fill_of(&wal, 4)), (Some(8), None, None));
        assert_eq!((wal.db_pages(), wal.frames()), (Some(3), 1));
    }

    #[test]
    fn damaged_checksum_ends_the_journal() {
        let w = journal(false, (1, 2), &[(&[(1, 1)], 1), (&[(2, 2)], 2), (&[(3, 3)], 3)]);
        let mut data = w.bytes();
        let second_page = HEADER_LEN + (FRAME_HEADER_LEN + PS) + FRAME_HEADER_LEN;
        data[second_page + 100] ^= 1;
        let wal = Wal::parse(data, PS).unwrap();
        assert_eq!(
            (fill_of(&wal, 1), fill_of(&wal, 2), fill_of(&wal, 3), wal.db_pages()),
            (Some(1), None, None, Some(1))
        );
    }

    #[test]
    fn the_database_can_shrink() {
        let w = journal(false, (1, 2), &[(&[(1, 1), (5, 5)], 5), (&[(1, 2)], 2)]);
        let wal = Wal::parse(w.bytes(), PS).unwrap();
        assert_eq!(wal.db_pages(), Some(2));
    }

    #[test]
    fn empty_or_invalid_journal_counts_as_empty() {
        let header_only = WalWriter::new(PS, (1, 2), false).bytes();
        let mut bad_header = journal(false, (1, 2), &[(&[(1, 1)], 1)]).bytes();
        bad_header[12] ^= 1; // the checkpoint number, covered by the header checksum
        let mut other_magic = header_only.clone();
        other_magic[3] = 0;
        for data in [Vec::new(), vec![0; 20], header_only, bad_header, other_magic] {
            let wal = Wal::parse(data, PS).unwrap();
            assert_eq!((wal.db_pages(), wal.frames(), fill_of(&wal, 1)), (None, 0, None));
        }
    }

    #[test]
    fn torn_last_frame_is_ignored() {
        let mut data = journal(false, (1, 2), &[(&[(1, 1)], 1), (&[(2, 2)], 2)]).bytes();
        data.truncate(data.len() - 100);
        let wal = Wal::parse(data, PS).unwrap();
        assert_eq!((wal.db_pages(), fill_of(&wal, 2)), (Some(1), None));
    }

    #[test]
    fn a_frame_added_over_old_ones_is_noticed() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("db-wal");
        // the journal of a new generation over a longer old one: two frames, then old frames
        let old = journal(false, (1, 2), &[(&[(1, 1), (2, 2), (3, 3)], 3)]).bytes();
        let mut w = journal(false, (2, 9), &[(&[(1, 8)], 3)]);
        let mut data = old.clone();
        let first = w.bytes();
        data[..first.len()].copy_from_slice(&first);
        std::fs::write(&path, &data).unwrap();
        let wal = Wal::parse(data.clone(), PS).unwrap();
        assert!(wal.still_on_disk(&path));

        // the writer adds a commit over the old frames: the same size
        w.frame(2, &page(7), 3);
        let more = w.bytes();
        data[..more.len()].copy_from_slice(&more);
        std::fs::write(&path, &data).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), old.len() as u64);
        assert!(!wal.still_on_disk(&path));

        // a new generation: another header, the same size
        let restarted = journal(false, (3, 1), &[(&[(1, 5)], 3)]).bytes();
        let mut data2 = old.clone();
        data2[..restarted.len()].copy_from_slice(&restarted);
        std::fs::write(&path, &data2).unwrap();
        assert!(!wal.still_on_disk(&path));

        // no journal, then one
        let none = Wal::parse(Vec::new(), PS).unwrap();
        assert!(none.still_on_disk(&d.path().join("absent")));
        assert!(!none.still_on_disk(&path));
    }

    #[test]
    fn other_page_size_or_version_is_an_error() {
        let data = WalWriter::new(1024, (1, 2), false).bytes();
        assert!(Wal::parse(data, PS).unwrap_err().to_string().contains("WAL page size 1024"));
        let mut data = WalWriter::new(PS, (1, 2), false).bytes();
        data[4..8].copy_from_slice(&3_007_001u32.to_be_bytes());
        let sum = checksum(&data[..24], (0, 0), false);
        data[24..28].copy_from_slice(&sum.0.to_be_bytes());
        data[28..32].copy_from_slice(&sum.1.to_be_bytes());
        assert!(Wal::parse(data, PS).unwrap_err().to_string().contains("unsupported WAL version"));
    }
}
