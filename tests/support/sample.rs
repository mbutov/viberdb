//! Synthetic SEE-encrypted databases for tests: a plain SQLite database with 12 reserved bytes per page,
//! encrypted page by page the way Viber's driver does it (AES-128-OFB, IV = page number LE32 + nonce from
//! the reserve, bytes 16-23 of page 1 open), and WAL journals with encrypted frames and checksums over the
//! ciphertext.
//!
//! Self-contained (std, aes, ofb, rusqlite), so that the unit tests (`src/main.rs` includes it) and the
//! integration tests in `tests/` share it. Its cipher is a second, independent implementation of the one in
//! `src/store/see.rs`: the tests decrypt its output with see.rs, which is checked against vectors of the
//! research lab.
#![allow(
    dead_code,
    unsafe_code,
    reason = "each test crate uses a part; the reserve of a page is set through the C API"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use aes::Aes128;
use ofb::Ofb;
use ofb::cipher::{KeyIvInit, StreamCipher};
use rusqlite::Connection;

pub const RESERVE: usize = 12;
/// The key of the samples as `PRAGMA key` would take it; the AES key is these bytes after the prefix,
/// repeated up to 16.
pub const SECRET: &[u8] = b"aes128:sample-key";

pub fn aes_key() -> [u8; 16] {
    let s = &SECRET[7..];
    std::array::from_fn(|i| s[i % s.len()])
}

/// A plain database at `path` with `page_size`, 12 reserved bytes per page and the header of a WAL
/// database (bytes 18-19 = 2), like viber.db before encryption; `sql` fills it.
pub fn plain_db(path: &Path, page_size: u32, sql: &str) {
    plain_db_with_reserve(path, page_size, RESERVE, sql);
}

/// plain_db() with another reserve: 0 is an open database of an old Viber, or one Viber converts to SEE in
/// place (spec 016).
pub fn plain_db_with_reserve(path: &Path, page_size: u32, reserve_bytes: usize, sql: &str) {
    let con = Connection::open(path).unwrap();
    con.execute_batch(&format!("PRAGMA page_size={page_size};")).unwrap();
    let mut reserve = std::os::raw::c_int::try_from(reserve_bytes).unwrap();
    // SAFETY: a valid open connection, the "main" schema and a pointer to an int, as the file control wants
    let rc = unsafe {
        rusqlite::ffi::sqlite3_file_control(
            con.handle(),
            c"main".as_ptr(),
            rusqlite::ffi::SQLITE_FCNTL_RESERVE_BYTES,
            (&mut reserve as *mut std::os::raw::c_int).cast(),
        )
    };
    assert_eq!(rc, rusqlite::ffi::SQLITE_OK);
    con.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
    con.execute_batch(sql).unwrap();
    drop(con); // the last connection checkpoints and removes the WAL
    let head = fs::read(path).unwrap();
    assert_eq!((head[18], head[19], usize::from(head[20])), (2, 2, reserve_bytes), "{}", path.display());
}

/// Runs `steps` (one transaction each) on the plain WAL database `path` and returns its file and WAL
/// as they are before any checkpoint. When this returns, the connection is closed and `path` holds the
/// state after all the steps: the reference for the decryption.
pub fn plain_wal(path: &Path, steps: &[&str]) -> (Vec<u8>, Vec<u8>) {
    let con = Connection::open(path).unwrap();
    con.execute_batch("PRAGMA wal_autocheckpoint=0;").unwrap();
    for s in steps {
        con.execute_batch(s).unwrap();
    }
    let db = fs::read(path).unwrap();
    let wal = fs::read(wal_path(path)).unwrap();
    drop(con);
    (db, wal)
}

pub fn wal_path(db: &Path) -> PathBuf {
    let mut s = db.as_os_str().to_owned();
    s.push("-wal");
    PathBuf::from(s)
}

/// A nonce no other call in this process returns.
pub fn fresh_nonce() -> [u8; 12] {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let seed = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let mut out = [0u8; 12];
    out[..8].copy_from_slice(&splitmix(seed ^ n.rotate_left(32) ^ u64::from(std::process::id())).to_le_bytes());
    out[8..].copy_from_slice(&(n as u32).to_le_bytes());
    out
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// The AES-128 key of a hexkey as the SEE driver takes it (no prefix: the first 16 bytes; `aes128:`
/// prefix: the bytes after it, repeated), e.g. of the machine-id or username scheme.
pub fn key_of_hexkey(hexkey: &str) -> [u8; 16] {
    let bytes: Vec<u8> =
        (0..hexkey.len()).step_by(2).map(|i| u8::from_str_radix(&hexkey[i..i + 2], 16).unwrap()).collect();
    let s = bytes.strip_prefix(b"aes128:").unwrap_or(&bytes);
    std::array::from_fn(|i| s[i % s.len()])
}

/// Encrypts a plain page of `pgno` in place with `nonce` (into the reserve), with the sample key.
pub fn encrypt_page(pgno: u32, page: &mut [u8], nonce: [u8; 12]) {
    encrypt_page_with(&aes_key(), pgno, page, nonce);
}

pub fn encrypt_page_with(key: &[u8; 16], pgno: u32, page: &mut [u8], nonce: [u8; 12]) {
    encrypt_page_reserve(key, pgno, page, RESERVE, nonce);
}

/// Encrypts a page with `reserve` bytes at its end: the first min(reserve, 12) bytes of `nonce` go there
/// and into the IV, the rest of the IV is zeros.
pub fn encrypt_page_reserve(key: &[u8; 16], pgno: u32, page: &mut [u8], reserve: usize, nonce: [u8; 12]) {
    let usable = page.len() - reserve;
    let len = reserve.min(12);
    page[usable..usable + len].copy_from_slice(&nonce[..len]);
    let mut iv = [0u8; 16];
    iv[..4].copy_from_slice(&pgno.to_le_bytes());
    iv[4..4 + len].copy_from_slice(&nonce[..len]);
    let open: Vec<u8> = page[16..24].to_vec();
    Ofb::<Aes128>::new(key.into(), &iv.into()).apply_keystream(&mut page[..usable]);
    if pgno == 1 {
        page[16..24].copy_from_slice(&open);
    }
}

pub fn page_size_of(db: &[u8]) -> usize {
    match u16::from_be_bytes([db[16], db[17]]) {
        1 => 65536,
        n => usize::from(n),
    }
}

/// A plain database file encrypted page by page, each page with a fresh nonce.
pub fn encrypt_db(plain: &[u8]) -> Vec<u8> {
    encrypt_db_with(&aes_key(), plain)
}

pub fn encrypt_db_with(key: &[u8; 16], plain: &[u8]) -> Vec<u8> {
    encrypt_db_reserve(key, plain, RESERVE)
}

/// encrypt_db_with() for a database with another reserve (byte 20 of its header).
pub fn encrypt_db_reserve(key: &[u8; 16], plain: &[u8], reserve: usize) -> Vec<u8> {
    let ps = page_size_of(plain);
    let mut out = plain.to_vec();
    for (i, page) in out.chunks_mut(ps).enumerate() {
        encrypt_page_reserve(key, i as u32 + 1, page, reserve, fresh_nonce());
    }
    out
}

/// Writes a WAL journal frame by frame, with the running checksum of SQLite.
pub struct WalWriter {
    data: Vec<u8>,
    page_size: usize,
    salt: (u32, u32),
    big_endian: bool,
    sum: (u32, u32),
    /// the key of encrypted_frame()
    pub key: [u8; 16],
    /// the reserve encrypted_frame() encrypts with; None: it writes the page as it is (an open database)
    pub reserve: Option<usize>,
    /// (page number, page, size after commit or 0) of every frame
    pub frames: Vec<(u32, Vec<u8>, u32)>,
}

impl WalWriter {
    pub fn new(page_size: usize, salt: (u32, u32), big_endian: bool) -> WalWriter {
        let magic: u32 = if big_endian { 0x377f_0683 } else { 0x377f_0682 };
        let mut data = Vec::new();
        for v in [magic, 3_007_000, page_size as u32, 0, salt.0, salt.1] {
            data.extend_from_slice(&v.to_be_bytes());
        }
        let sum = checksum(&data, (0, 0), big_endian);
        data.extend_from_slice(&sum.0.to_be_bytes());
        data.extend_from_slice(&sum.1.to_be_bytes());
        WalWriter { data, page_size, salt, big_endian, sum, key: aes_key(), reserve: Some(RESERVE), frames: Vec::new() }
    }

    /// Appends a frame with `page` as it is (already encrypted, or a test pattern).
    pub fn frame(&mut self, pgno: u32, page: &[u8], commit: u32) {
        assert_eq!(page.len(), self.page_size);
        let mut head = Vec::with_capacity(24);
        for v in [pgno, commit, self.salt.0, self.salt.1] {
            head.extend_from_slice(&v.to_be_bytes());
        }
        self.sum = checksum(&head[..8], self.sum, self.big_endian);
        self.sum = checksum(page, self.sum, self.big_endian);
        head.extend_from_slice(&self.sum.0.to_be_bytes());
        head.extend_from_slice(&self.sum.1.to_be_bytes());
        self.data.extend_from_slice(&head);
        self.data.extend_from_slice(page);
        self.frames.push((pgno, page.to_vec(), commit));
    }

    /// Appends a frame of a plain page, encrypted with a fresh nonce.
    pub fn encrypted_frame(&mut self, pgno: u32, plain: &[u8], commit: u32) {
        let mut page = plain.to_vec();
        if let Some(reserve) = self.reserve {
            encrypt_page_reserve(&self.key, pgno, &mut page, reserve, fresh_nonce());
        }
        self.frame(pgno, &page, commit);
    }

    pub fn bytes(&self) -> Vec<u8> {
        self.data.clone()
    }

    /// What a checkpoint does to the database file `db`: the frames up to the last commit written over its
    /// pages, the file cut or grown to the size of that commit.
    pub fn checkpoint(&self, db: &[u8]) -> Vec<u8> {
        let ps = self.page_size;
        let mut out = db.to_vec();
        let Some(last) = self.frames.iter().rposition(|f| f.2 != 0) else { return out };
        for (pgno, page, _) in &self.frames[..=last] {
            let start = (*pgno as usize - 1) * ps;
            if out.len() < start + ps {
                out.resize(start + ps, 0);
            }
            out[start..start + ps].copy_from_slice(page);
        }
        out.truncate(self.frames[last].2 as usize * ps);
        out
    }
}

/// The frames of a plain WAL written by SQLite, encrypted: same salt, page numbers and commits, fresh
/// nonces, checksums over the ciphertext. Frames after the first invalid one are not taken.
pub fn encrypt_wal(plain: &[u8]) -> WalWriter {
    encrypt_wal_with(&aes_key(), plain)
}

pub fn encrypt_wal_with(key: &[u8; 16], plain: &[u8]) -> WalWriter {
    rewrite_wal(key, plain, Some(RESERVE))
}

/// The frames of a plain WAL encrypted with `reserve` (None: kept open, as an open database has them).
pub fn rewrite_wal(key: &[u8; 16], plain: &[u8], reserve: Option<usize>) -> WalWriter {
    let be32 = |off: usize| u32::from_be_bytes([plain[off], plain[off + 1], plain[off + 2], plain[off + 3]]);
    let big_endian = be32(0) == 0x377f_0683;
    let ps = be32(8) as usize;
    let salt = (be32(16), be32(20));
    let mut w = WalWriter::new(ps, salt, big_endian);
    w.key = *key;
    w.reserve = reserve;
    let mut sum = (be32(24), be32(28));
    let mut off = 32;
    while off + 24 + ps <= plain.len() && (be32(off + 8), be32(off + 12)) == salt {
        sum = checksum(&plain[off..off + 8], sum, big_endian);
        sum = checksum(&plain[off + 24..off + 24 + ps], sum, big_endian);
        if sum != (be32(off + 16), be32(off + 20)) {
            break;
        }
        w.encrypted_frame(be32(off), &plain[off + 24..off + 24 + ps], be32(off + 4));
        off += 24 + ps;
    }
    w
}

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

/// Writes viber.db (and viber.db-wal, or removes it) into `dir`, as a live profile has them.
pub fn write_live(dir: &Path, db: &[u8], wal: Option<&[u8]>) -> PathBuf {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join("viber.db");
    fs::write(&path, db).unwrap();
    match wal {
        Some(w) => fs::write(wal_path(&path), w).unwrap(),
        None => {
            let _ = fs::remove_file(wal_path(&path));
        }
    }
    path
}

/// The rows of every table of a database, for comparing a decrypted copy with its reference.
pub fn dump(path: &Path) -> Vec<String> {
    let con = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let mut tables: Vec<String> = con
        .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    tables.sort();
    let mut out = Vec::new();
    for t in tables {
        let mut st = con.prepare(&format!("SELECT * FROM \"{t}\" ORDER BY rowid")).unwrap();
        let n = st.column_count();
        let rows = st
            .query_map([], |r| {
                let cols: Vec<String> = (0..n).map(|i| format!("{:?}", r.get_ref(i).unwrap())).collect();
                Ok(format!("{t}: {}", cols.join("|")))
            })
            .unwrap();
        out.extend(rows.map(Result::unwrap));
    }
    out
}
