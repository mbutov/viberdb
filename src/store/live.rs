//! The live database of an account: viber.db and viber.db-wal read as bytes, never opened with SQLite and
//! never locked (constitution, I; spec FR-002), in a consistent state (research R5): the size and mtime of
//! both files are taken before and after a read, the header of the WAL and the frame after its last valid
//! one are looked at again after it, and a read during which anything changed is repeated.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use crate::base::error::{Error, IoContext, Result, fail};
use crate::base::hash::xxh64;
use crate::base::paths::show;
use crate::store::io::read_at;
use crate::store::see::{Layout, NONCE_LEN, Nonce, SQLITE_MAGIC};
use crate::store::wal::Wal;

/// Reads of the live files before giving up (the caller then answers from the cache it has).
pub const TRIES: u32 = 5;

pub fn wal_path(db: &Path) -> PathBuf {
    let mut s = db.as_os_str().to_owned();
    s.push("-wal");
    PathBuf::from(s)
}

/// Size and modification time (ns since the epoch) of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub len: u64,
    pub mtime_ns: i64,
}

impl Stamp {
    fn of(path: &Path) -> Option<Stamp> {
        let m = fs::metadata(path).ok()?;
        let ns = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        Some(Stamp { len: m.len(), mtime_ns: i64::try_from(ns).unwrap_or(i64::MAX) })
    }
}

/// The state of viber.db and its WAL: the same state means the same contents. The WAL is reused after
/// a checkpoint and often keeps its size, hence the mtime.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub db: Option<Stamp>,
    pub wal: Option<Stamp>,
}

impl State {
    pub fn of(db: &Path) -> State {
        State { db: Stamp::of(db), wal: Stamp::of(&wal_path(db)) }
    }

    /// {"db": [len, mtime_ns], "wal": [len, mtime_ns]}, a missing file left out.
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (name, stamp) in [("db", self.db), ("wal", self.wal)] {
            if let Some(s) = stamp {
                m.insert(name.into(), json!([s.len, s.mtime_ns]));
            }
        }
        Value::Object(m)
    }

    pub fn from_json(v: &Value) -> Option<State> {
        let stamp = |name| -> Option<Option<Stamp>> {
            match v.get(name) {
                None => Some(None),
                Some(Value::Array(a)) if a.len() == 2 => {
                    Some(Some(Stamp { len: a[0].as_u64()?, mtime_ns: a[1].as_i64()? }))
                }
                Some(_) => None,
            }
        };
        v.as_object()?;
        Some(State { db: stamp("db")?, wal: stamp("wal")? })
    }
}

/// What tells two versions of a page apart: its nonce, or where there is none (an open database, an
/// encrypted one with a reserve under 12) the XXH64 of its bytes in the first 8 bytes (spec 016 FR-013).
/// Zeros for a page without data.
pub type Version = Nonce;

/// The version of a page by its bytes.
pub fn hash_version(page: &[u8]) -> Version {
    let mut v = [0u8; NONCE_LEN];
    v[..8].copy_from_slice(&xxh64(page).to_le_bytes());
    v
}

/// The live database as one read sees it: the file opened for reading, the WAL in memory. The pages it
/// gives are only consistent inside read_consistent().
pub struct Snapshot {
    path: PathBuf,
    file: File,
    file_pages: u32,
    layout: Layout,
    /// page 1 is not the open SQLite header
    encrypted: bool,
    pages: u32,
    wal: Wal,
}

impl Snapshot {
    pub fn open(db: &Path) -> Result<Snapshot> {
        let file = File::open(db).at(db)?;
        let len = file.metadata().at(db)?.len();
        let mut head = [0u8; 28];
        if len < head.len() as u64 {
            return fail(format!("{}: too short for an SQLite database ({len} bytes)", show(db)));
        }
        read_at(&file, &mut head, 0).at(db)?;
        let layout = Layout::from_header(&head).map_err(|e| Error::Msg(format!("{}: {e}", show(db))))?;
        let ps = layout.page_size as u64;
        let file_pages = u32::try_from(len / ps).map_err(|_| Error::Msg(format!("{}: too large", show(db))))?;
        let wal_bytes = match fs::read(wal_path(db)) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e).at(&wal_path(db)),
        };
        let wal =
            Wal::parse(wal_bytes, layout.page_size).map_err(|e| Error::Msg(format!("{}: {e}", show(&wal_path(db)))))?;
        let pages = match wal.db_pages() {
            Some(n) => n,
            None if len % ps != 0 => {
                return fail(format!("{}: page {}: truncated ({} of {ps} bytes)", show(db), file_pages + 1, len % ps));
            }
            None => file_pages,
        };
        let encrypted = &head[..16] != SQLITE_MAGIC;
        Ok(Snapshot { path: db.to_path_buf(), file, file_pages, layout, encrypted, pages, wal })
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The database is encrypted (SEE), not an open SQLite file.
    pub fn encrypted(&self) -> bool {
        self.encrypted
    }

    /// The versions of the pages are their hashes: the pages have no nonce.
    pub fn hashed(&self) -> bool {
        !self.encrypted || !self.layout.has_nonce()
    }

    /// The versions of pages 1..=pages(): the nonces, or the hashes of the pages (hashed()).
    pub fn versions(&self) -> Result<Vec<Version>> {
        if !self.hashed() {
            return self.nonces();
        }
        let mut out = Vec::with_capacity(self.pages as usize);
        let mut page = vec![0u8; self.layout.page_size];
        for pgno in 1..=self.pages {
            out.push(if self.page(pgno, &mut page)? { hash_version(&page) } else { [0; NONCE_LEN] });
        }
        Ok(out)
    }

    /// Size of the database in pages: after the last commit in the WAL, else of the file.
    pub fn pages(&self) -> u32 {
        self.pages
    }

    /// Committed frames in the WAL.
    pub fn wal_frames(&self) -> usize {
        self.wal.frames()
    }

    /// The page is the WAL's version (else the file's).
    #[cfg(test)]
    pub fn in_wal(&self, pgno: u32) -> bool {
        self.wal.page(pgno).is_some()
    }

    /// Reads the current version of page `pgno` (encrypted) into `buf` (page_size bytes). False: the page
    /// holds no data and `buf` is zeros - the lock-byte page, or a page past the end of the file that the
    /// WAL does not have (SQLite reads zeros there too). Such a page is not decrypted.
    pub fn page(&self, pgno: u32, buf: &mut [u8]) -> Result<bool> {
        if pgno == 0 || pgno > self.pages {
            return fail(format!("{}: page {pgno}: beyond the end of the database", show(&self.path)));
        }
        if pgno == self.layout.lock_page() {
            buf.fill(0);
            return Ok(false);
        }
        if let Some(p) = self.wal.page(pgno) {
            buf.copy_from_slice(p);
            return Ok(true);
        }
        if pgno > self.file_pages {
            buf.fill(0);
            return Ok(false);
        }
        let off = u64::from(pgno - 1) * self.layout.page_size as u64;
        read_at(&self.file, buf, off).at(&self.path)?;
        Ok(true)
    }

    /// The nonces of pages 1..=pages() in their current versions; zeros for pages without data.
    fn nonces(&self) -> Result<Vec<Nonce>> {
        let from_file = self.pages.min(self.file_pages);
        let mut out = read_nonces(&self.file, self.layout, from_file).at(&self.path)?;
        out.resize(self.pages as usize, [0; NONCE_LEN]);
        for (i, n) in out.iter_mut().enumerate() {
            if let Some(p) = self.wal.page(i as u32 + 1) {
                *n = self.layout.nonce(p);
            }
        }
        Ok(out)
    }

    /// The WAL this snapshot read is still the one on disk (wal::Wal::still_on_disk).
    fn wal_unchanged(&self) -> bool {
        self.wal.still_on_disk(&wal_path(&self.path))
    }
}

/// The nonces of the first `pages` pages of a database file of `layout` (an encrypted one or the cache):
/// only the 12 bytes of each reserve are read; the lock-byte page is not read and has zeros.
pub fn read_nonces(file: &File, layout: Layout, pages: u32) -> io::Result<Vec<Nonce>> {
    let ps = layout.page_size as u64;
    let lock = layout.lock_page();
    let mut out = vec![[0u8; NONCE_LEN]; pages as usize];
    for (i, nonce) in out.iter_mut().enumerate() {
        let pgno = i as u32 + 1;
        if pgno != lock {
            read_at(file, nonce, i as u64 * ps + layout.usable() as u64)?;
        }
    }
    Ok(out)
}

/// What a consistent read gave, with the state of the files it saw.
#[derive(Debug)]
pub struct Consistent<T> {
    pub value: T,
    pub state: State,
    pub attempts: u32,
}

/// Runs `read` on a snapshot of the live database until the files did not change while it ran, up to
/// TRIES times with growing pauses; None when they kept changing. An error of a read during which the
/// files changed counts as a failed attempt (it may come from a half-written page).
pub fn read_consistent<T>(
    db: &Path,
    pause: &mut dyn FnMut(Duration),
    mut read: impl FnMut(&Snapshot) -> Result<T>,
) -> Result<Option<Consistent<T>>> {
    for attempt in 1..=TRIES {
        let before = State::of(db);
        let (result, wal_same) = match Snapshot::open(db) {
            Ok(snap) => (read(&snap), snap.wal_unchanged()),
            Err(e) => (Err(e), true),
        };
        // size and mtime miss a write within one tick of a coarse clock: the WAL is checked by content too
        if before == State::of(db) && wal_same {
            return result.map(|value| Some(Consistent { value, state: before, attempts: attempt }));
        }
        if attempt < TRIES {
            pause(Duration::from_millis(200 * u64::from(attempt)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::{self, WalWriter};
    use crate::store::see::Key;
    use std::time::SystemTime;

    fn key() -> Key {
        Key::from_secret(sample::SECRET).unwrap()
    }

    /// An encrypted database of `pages` pages of 512 bytes; page N is filled with N (page 1 has a header).
    fn encrypted(pages: u32) -> Vec<u8> {
        let mut db = Vec::new();
        for pgno in 1..=pages {
            db.extend_from_slice(&plain_page(pgno, pgno as u8));
        }
        sample::encrypt_db(&db)
    }

    fn plain_page(pgno: u32, fill: u8) -> Vec<u8> {
        let mut p = vec![fill; 512];
        if pgno == 1 {
            p[..16].copy_from_slice(crate::store::see::SQLITE_MAGIC);
            p[16..21].copy_from_slice(&[2, 0, 2, 2, 12]);
        }
        p
    }

    fn decrypted(snap: &Snapshot, pgno: u32) -> u8 {
        let mut buf = vec![0u8; 512];
        snap.page(pgno, &mut buf).unwrap();
        key().decrypt_page(pgno, &mut buf, snap.layout()).unwrap();
        buf[100]
    }

    fn no_pause() -> impl FnMut(Duration) {
        |_| {}
    }

    #[test]
    fn effective_pages_come_from_the_wal_or_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = encrypted(4);
        let mut w = WalWriter::new(512, (3, 4), false);
        w.encrypted_frame(2, &plain_page(2, 20), 0);
        w.encrypted_frame(5, &plain_page(5, 50), 5);
        w.encrypted_frame(3, &plain_page(3, 30), 0); // not committed
        let path = sample::write_live(dir.path(), &db, Some(&w.bytes()));

        let snap = Snapshot::open(&path).unwrap();
        assert_eq!((snap.layout(), snap.pages(), snap.wal_frames()), (Layout { page_size: 512, reserve: 12 }, 5, 2));
        let fills: Vec<u8> = (1..=5).map(|p| decrypted(&snap, p)).collect();
        assert_eq!(fills, [1, 20, 3, 4, 50]);
        assert!(snap.in_wal(2) && !snap.in_wal(3));

        let nonces = snap.nonces().unwrap();
        assert_eq!(nonces.len(), 5);
        let layout = snap.layout();
        assert_eq!(nonces[0], layout.nonce(&db[..512]));
        assert_eq!(nonces[1], layout.nonce(&w.frames[0].1));
        assert_eq!(nonces[2], layout.nonce(&db[1024..1536]));
        assert_eq!(nonces[4], layout.nonce(&w.frames[1].1));
    }

    #[test]
    fn wal_can_shrink_the_database() {
        let dir = tempfile::tempdir().unwrap();
        let mut w = WalWriter::new(512, (3, 4), false);
        w.encrypted_frame(1, &plain_page(1, 9), 2);
        let path = sample::write_live(dir.path(), &encrypted(6), Some(&w.bytes()));
        let snap = Snapshot::open(&path).unwrap();
        assert_eq!((snap.pages(), snap.nonces().unwrap().len()), (2, 2));
        assert!(snap.page(3, &mut [0u8; 512]).unwrap_err().to_string().contains("page 3: beyond the end"));
    }

    #[test]
    fn pages_without_data_are_zeros() {
        // the lock-byte page moved to page 3 (only in this thread); the WAL grows the database to 7 pages
        crate::store::see::TEST_PENDING_BYTE.with(|c| c.set(2 * 512));
        let dir = tempfile::tempdir().unwrap();
        let mut w = WalWriter::new(512, (3, 4), false);
        w.encrypted_frame(7, &plain_page(7, 70), 7);
        let path = sample::write_live(dir.path(), &encrypted(5), Some(&w.bytes()));
        let snap = Snapshot::open(&path).unwrap();
        let mut buf = vec![1u8; 512];
        assert!(!snap.page(3, &mut buf).unwrap(), "the lock-byte page");
        assert!(buf.iter().all(|&b| b == 0));
        assert!(!snap.page(6, &mut buf).unwrap(), "past the end of the file, not in the WAL");
        assert!(buf.iter().all(|&b| b == 0));
        assert!(snap.page(7, &mut buf).unwrap() && snap.page(4, &mut buf).unwrap());
        let nonces = snap.nonces().unwrap();
        assert_eq!((nonces.len(), nonces[2], nonces[5]), (7, [0; 12], [0; 12]));
        assert_ne!(nonces[3], [0; 12]);
        crate::store::see::TEST_PENDING_BYTE.with(|c| c.set(0x4000_0000));
    }

    #[test]
    fn a_wal_rewritten_within_one_tick_is_read_again() {
        let dir = tempfile::tempdir().unwrap();
        // a new generation of the WAL over a longer old one
        let mut old = WalWriter::new(512, (1, 2), false);
        for pgno in 1..=3 {
            old.encrypted_frame(pgno, &plain_page(pgno, 9), if pgno == 3 { 3 } else { 0 });
        }
        let mut w = WalWriter::new(512, (2, 5), false);
        w.encrypted_frame(2, &plain_page(2, 20), 3);
        let mut data = old.bytes();
        data[..w.bytes().len()].copy_from_slice(&w.bytes());
        let path = sample::write_live(dir.path(), &encrypted(3), Some(&data));
        let wal = wal_path(&path);
        let mtime = fs::metadata(&wal).unwrap().modified().unwrap();
        let mut calls = 0;
        let got = read_consistent(&path, &mut no_pause(), |snap| {
            calls += 1;
            if calls == 1 {
                // Viber commits one more frame over the old ones: same size, same mtime (a coarse clock)
                w.encrypted_frame(3, &plain_page(3, 30), 3);
                data[..w.bytes().len()].copy_from_slice(&w.bytes());
                fs::write(&wal, &data).unwrap();
                File::options().write(true).open(&wal).unwrap().set_modified(mtime).unwrap();
            }
            Ok(decrypted(snap, 3))
        })
        .unwrap()
        .unwrap();
        assert_eq!((got.attempts, got.value), (2, 30));
    }

    #[test]
    fn without_wal_the_file_counts() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(3), None);
        let snap = Snapshot::open(&path).unwrap();
        assert_eq!((snap.pages(), snap.wal_frames()), (3, 0));
        assert_eq!(decrypted(&snap, 3), 3);
        fs::write(wal_path(&path), b"").unwrap(); // an empty WAL
        assert_eq!(Snapshot::open(&path).unwrap().pages(), 3);
    }

    #[test]
    fn damaged_files_name_the_page() {
        let dir = tempfile::tempdir().unwrap();
        let mut db = encrypted(3);
        db.truncate(1100);
        let path = sample::write_live(dir.path(), &db, None);
        let err = Snapshot::open(&path).err().unwrap().to_string();
        assert!(err.ends_with("viber.db: page 3: truncated (76 of 512 bytes)"), "{err}");

        let mut db = encrypted(1);
        db[20] = 250; // a reserve that leaves too little of the page
        let path = sample::write_live(dir.path(), &db, None);
        let err = Snapshot::open(&path).err().unwrap().to_string();
        assert!(err.contains("viber.db: not an SQLite database (reserve 250"), "{err}");

        let path = sample::write_live(dir.path(), b"short", None);
        assert!(Snapshot::open(&path).err().unwrap().to_string().contains("too short"));
        assert!(Snapshot::open(&dir.path().join("none.db")).is_err());
    }

    #[test]
    fn state_round_trips_through_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(1), Some(b"x"));
        let st = State::of(&path);
        assert!(st.db.is_some() && st.wal.is_some());
        assert_eq!(State::from_json(&st.to_json()), Some(st));
        let none = State::of(&dir.path().join("none.db"));
        assert_eq!(none.to_json(), json!({}));
        assert_eq!(State::from_json(&json!({})), Some(none));
        assert_eq!(State::from_json(&json!({"db": [1]})), None);
        assert_eq!(State::from_json(&json!([])), None);
    }

    #[test]
    fn a_read_during_a_change_is_repeated() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(2), None);
        let mut calls = 0;
        let got = read_consistent(&path, &mut no_pause(), |snap| {
            calls += 1;
            if calls == 1 {
                // Viber appends to its WAL while we read
                fs::write(wal_path(&path), b"some frames").unwrap();
            }
            Ok(snap.pages())
        })
        .unwrap()
        .unwrap();
        assert_eq!((got.value, got.attempts, calls), (2, 2, 2));
        assert_eq!(got.state, State::of(&path));
    }

    #[test]
    fn gives_up_when_the_files_keep_changing() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(2), None);
        let mut pauses = Vec::new();
        let mut calls = 0u64;
        let got = read_consistent(&path, &mut |d| pauses.push(d), |_| {
            calls += 1;
            let f = File::options().write(true).open(&path).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(calls)).unwrap();
            fail::<()>("half a page")
        })
        .unwrap();
        assert!(got.is_none());
        assert_eq!(calls, u64::from(TRIES));
        assert_eq!(pauses.len(), TRIES as usize - 1);
    }

    #[test]
    fn an_error_without_a_change_is_returned() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(2), None);
        let err = read_consistent(&path, &mut no_pause(), |_| fail::<()>("broken")).unwrap_err();
        assert_eq!(err.to_string(), "broken");
    }

    #[test]
    fn the_live_files_are_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = sample::write_live(dir.path(), &encrypted(3), Some(&WalWriter::new(512, (1, 2), false).bytes()));
        let before: Vec<_> = [path.clone(), wal_path(&path)].iter().map(|p| fs::read(p).unwrap()).collect();
        let state = State::of(&path);
        read_consistent(&path, &mut no_pause(), super::Snapshot::nonces).unwrap().unwrap();
        let after: Vec<_> = [path.clone(), wal_path(&path)].iter().map(|p| fs::read(p).unwrap()).collect();
        assert_eq!(before, after);
        assert_eq!(state, State::of(&path));
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names.len(), 2, "no -shm or journal next to the live files: {names:?}");
    }
}
