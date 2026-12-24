//! The SQLite SEE page format as Viber Desktop writes it (specs/001-native-decryption/research.md, R1-R2).
//!
//! A page is AES-OFB encrypted over its usable part `[0, page_size - reserve)`. The reserve at the end of
//! the page starts with a 12-byte nonce, stored in the clear and new on every write of the page.
//! IV = page number (4 bytes, little-endian) + nonce; there is no MAC. A database Viber converted from an
//! open one keeps its reserve, mostly 0: the nonce is the first min(reserve, 12) bytes of the reserve,
//! padded with zeros, and does not change between writes (spec 016 FR-012). On page 1 the bytes 16-23 (page
//! size, versions, reserve, payload fractions) stay in the clear, so the layout is known before the key;
//! the change counter (24-27) is encrypted like the rest.

use std::fmt;
use std::ops::Range;

use aes::{Aes128, Aes256};
use ofb::Ofb;
use ofb::cipher::{KeyIvInit, StreamCipher};

use crate::base::error::{Result, fail};

pub const NONCE_LEN: usize = 12;
pub type Nonce = [u8; NONCE_LEN];

pub const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
/// Bytes of page 1 the codec leaves in the clear.
pub const PAGE1_OPEN: Range<usize> = 16..24;
/// SQLite needs at least this many usable bytes per page.
const MIN_USABLE: usize = 480;

/// Page size and reserve of a database, from the open bytes of its page 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub page_size: usize,
    pub reserve: usize,
}

impl Layout {
    /// The layout from the first bytes of page 1 (at least 21). Errors say what is wrong, the caller
    /// adds the file name.
    pub fn from_header(head: &[u8]) -> Result<Layout> {
        if head.len() < 21 {
            return fail("too short for an SQLite database");
        }
        let raw = u16::from_be_bytes([head[16], head[17]]);
        let page_size = if raw == 1 { 65536 } else { usize::from(raw) };
        if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
            return fail(format!("not an SQLite database (page size {raw})"));
        }
        let reserve = usize::from(head[20]);
        if page_size - reserve < MIN_USABLE {
            return fail(format!("not an SQLite database (reserve {reserve} with page size {page_size})"));
        }
        Ok(Layout { page_size, reserve })
    }

    /// The part of a page that is encrypted.
    pub fn usable(&self) -> usize {
        self.page_size - self.reserve
    }

    /// The lock-byte page: the page with the byte at 1 GiB (SQLite's PENDING_BYTE). SQLite never writes
    /// it, neither into the file nor into the WAL; on Windows its bytes are where SQLite takes its locks.
    pub fn lock_page(&self) -> u32 {
        (pending_byte() / self.page_size as u64) as u32 + 1
    }

    /// The reserve holds a whole nonce, new on every write of the page: a sync compares nonces. Without
    /// one it compares the hashes of the pages (cache/versions.rs).
    pub fn has_nonce(&self) -> bool {
        self.reserve >= NONCE_LEN
    }

    /// The nonce of a whole page: the first min(reserve, 12) bytes of the reserve, padded with zeros.
    pub fn nonce(&self, page: &[u8]) -> Nonce {
        let mut n = [0u8; NONCE_LEN];
        let len = self.reserve.min(NONCE_LEN);
        n[..len].copy_from_slice(&page[self.usable()..self.usable() + len]);
        n
    }
}

/// SQLite's PENDING_BYTE: the locks are taken on the bytes from here, the page with it holds no data.
const PENDING_BYTE: u64 = 0x4000_0000;

#[cfg(not(test))]
fn pending_byte() -> u64 {
    PENDING_BYTE
}

// A test moves the lock-byte page within reach of a small database (only in its own thread).
#[cfg(test)]
thread_local! {
    pub static TEST_PENDING_BYTE: std::cell::Cell<u64> = const { std::cell::Cell::new(PENDING_BYTE) };
}

#[cfg(test)]
fn pending_byte() -> u64 {
    TEST_PENDING_BYTE.with(std::cell::Cell::get)
}

/// An AES key of a database. Debug does not show the key, nothing else prints it.
#[derive(Clone)]
pub struct Key(KeyBytes);

#[derive(Clone)]
enum KeyBytes {
    Aes128([u8; 16]),
    Aes256([u8; 32]),
    /// an open database (spec 016 FR-002): the pages are taken as they are
    Plain,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Key({})", self.algorithm())
    }
}

impl Key {
    /// The key as the SEE driver makes it from the bytes of `PRAGMA key` / `hexkey`: the prefix `aes128:`
    /// or `aes256:` chooses the length (16 or 32 bytes) and is dropped, without one it is AES-128; the
    /// bytes repeat up to the length, extra ones are cut. None for an empty secret.
    pub fn from_secret(secret: &[u8]) -> Option<Key> {
        let (secret, wide) = if let Some(s) = secret.strip_prefix(b"aes256:") {
            (s, true)
        } else {
            (secret.strip_prefix(b"aes128:").unwrap_or(secret), false)
        };
        if secret.is_empty() {
            return None;
        }
        let mut bytes = secret.iter().copied().cycle();
        Some(Key(if wide {
            KeyBytes::Aes256(std::array::from_fn(|_| bytes.next().unwrap_or(0)))
        } else {
            KeyBytes::Aes128(std::array::from_fn(|_| bytes.next().unwrap_or(0)))
        }))
    }

    /// from_secret() of a hexkey (hex digits, as the key schemes and `--key` give it); None when it is not
    /// an even number of hex digits or empty.
    pub fn from_hex(hexkey: &str) -> Option<Key> {
        Key::from_secret(&unhex(hexkey.trim())?)
    }

    /// The "key" of an open database: it opens a page 1 with the SQLite header and decrypts nothing.
    pub fn plain() -> Key {
        Key(KeyBytes::Plain)
    }

    pub fn is_plain(&self) -> bool {
        matches!(self.0, KeyBytes::Plain)
    }

    pub fn algorithm(&self) -> &'static str {
        match self.0 {
            KeyBytes::Aes128(_) => "aes128",
            KeyBytes::Aes256(_) => "aes256",
            KeyBytes::Plain => "none",
        }
    }

    /// XORs `data` with the key stream of page `pgno` with `nonce`.
    fn apply(&self, pgno: u32, nonce: &Nonce, data: &mut [u8]) {
        let mut iv = [0u8; 16];
        iv[..4].copy_from_slice(&pgno.to_le_bytes());
        iv[4..].copy_from_slice(nonce);
        match &self.0 {
            KeyBytes::Aes128(k) => Ofb::<Aes128>::new(k.into(), &iv.into()).apply_keystream(data),
            KeyBytes::Aes256(k) => Ofb::<Aes256>::new(k.into(), &iv.into()).apply_keystream(data),
            KeyBytes::Plain => {}
        }
    }

    /// Decrypts page `pgno` in place; the reserve (with the nonce) stays as it is.
    pub fn decrypt_page(&self, pgno: u32, page: &mut [u8], layout: Layout) -> Result<()> {
        check_len(pgno, page, layout)?;
        let nonce = layout.nonce(page);
        self.crypt(pgno, &nonce, page, layout);
        Ok(())
    }

    /// Encrypts page `pgno` in place with `nonce`, which goes into the reserve (the rest of the reserve stays).
    /// viberdb never writes encrypted pages; the tests check the format with it.
    #[cfg(test)]
    pub fn encrypt_page(&self, pgno: u32, page: &mut [u8], layout: Layout, nonce: &Nonce) -> Result<()> {
        check_len(pgno, page, layout)?;
        let usable = layout.usable();
        let len = layout.reserve.min(NONCE_LEN);
        page[usable..usable + len].copy_from_slice(&nonce[..len]);
        let nonce = &layout.nonce(page);
        self.crypt(pgno, nonce, page, layout);
        Ok(())
    }

    fn crypt(&self, pgno: u32, nonce: &Nonce, page: &mut [u8], layout: Layout) {
        let mut open = [0u8; PAGE1_OPEN.end - PAGE1_OPEN.start];
        if pgno == 1 {
            open.copy_from_slice(&page[PAGE1_OPEN]);
        }
        self.apply(pgno, nonce, &mut page[..layout.usable()]);
        if pgno == 1 {
            page[PAGE1_OPEN].copy_from_slice(&open);
        }
    }

    /// The key opens the database: page 1 decrypts to the SQLite header.
    pub fn opens(&self, page1: &[u8], layout: Layout) -> bool {
        if page1.len() != layout.page_size {
            return false;
        }
        let mut head = [0u8; 16];
        head.copy_from_slice(&page1[..16]);
        if self.is_plain() {
            return &head == SQLITE_MAGIC;
        }
        self.apply(1, &layout.nonce(page1), &mut head);
        &head == SQLITE_MAGIC
    }
}

fn check_len(pgno: u32, page: &[u8], layout: Layout) -> Result<()> {
    if page.len() != layout.page_size {
        return fail(format!("page {pgno}: {} bytes instead of {}", page.len(), layout.page_size));
    }
    Ok(())
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::hash::hex;
    use sha2::{Digest, Sha256};

    fn layout(page_size: usize) -> Layout {
        Layout { page_size, reserve: 12 }
    }

    fn key_bytes(k: &Key) -> Vec<u8> {
        match &k.0 {
            KeyBytes::Aes128(b) => b.to_vec(),
            KeyBytes::Aes256(b) => b.to_vec(),
            KeyBytes::Plain => Vec::new(),
        }
    }

    /// A page as SQLite would have it before encryption: page 1 starts with the header.
    fn plain_page(pgno: u32, l: Layout) -> Vec<u8> {
        let mut p: Vec<u8> = (0..l.page_size).map(|i| (i * 7 + pgno as usize) as u8).collect();
        if pgno == 1 {
            p[..16].copy_from_slice(SQLITE_MAGIC);
            let size = if l.page_size == 65536 { 1 } else { l.page_size as u16 };
            p[16..18].copy_from_slice(&size.to_be_bytes());
            p[20] = l.reserve as u8;
        }
        p
    }

    #[test]
    fn key_from_secret() {
        assert_eq!(key_bytes(&Key::from_secret(b"aes128:secret").unwrap()), b"secretsecretsecr");
        assert_eq!(Key::from_secret(b"aes128:secret").unwrap().algorithm(), "aes128");
        let k = Key::from_secret(b"aes256:abc").unwrap();
        assert_eq!((k.algorithm(), key_bytes(&k)), ("aes256", b"abcabcabcabcabcabcabcabcabcabcab".to_vec()));
        // the machine-id scheme: 32 bytes of hexkey without a prefix, AES-128 takes the first 16
        let long: Vec<u8> = (0..32).collect();
        assert_eq!(key_bytes(&Key::from_secret(&long).unwrap()), long[..16]);
        assert!(Key::from_secret(b"").is_none());
        assert!(Key::from_secret(b"aes128:").is_none());
        assert_eq!(key_bytes(&Key::from_hex("6165733132383a6162").unwrap()), b"abababababababab");
        for bad in ["", "abc", "zz", "0\u{e9}0"] {
            assert!(Key::from_hex(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn debug_hides_the_key() {
        let shown = format!("{:?}", Key::from_secret(b"aes128:secret").unwrap());
        assert_eq!(shown, "Key(aes128)");
    }

    /// Vectors from the lab implementation (06-see-lab, methods/see_ofb.py) that was checked against the
    /// SEE driver of Viber in both directions; synthetic key and page. Page 1 with only bytes 16-23 open,
    /// as the codec in qsqlite.dll (Windows 21.6-27.3) and libqsqlite.so (Linux 29.7) does it
    /// (old-versions/encryption/see-reserve0-2026-12-23.md, section 6).
    #[test]
    fn matches_the_lab_implementation() {
        let l = layout(512);
        let nonce: Nonce = std::array::from_fn(|i| i as u8 + 1);
        let page = |first: &[u8]| {
            let mut p: Vec<u8> = (0..l.usable()).map(|i| (i * 7 % 256) as u8).collect();
            p[..first.len()].copy_from_slice(first);
            p.extend_from_slice(&nonce);
            p
        };
        let sha = |p: &[u8]| hex(&Sha256::digest(p));

        let key = Key::from_secret(b"aes128:secret").unwrap();
        let mut p5 = page(&[]);
        key.encrypt_page(5, &mut p5, l, &nonce).unwrap();
        assert_eq!(sha(&p5), "d6a10410f6d2c5bee6624959d47c40220e287844f4fc93a156ce640b9e173147");

        let mut head = SQLITE_MAGIC.to_vec();
        head.extend_from_slice(&[2, 0, 2, 2, 12, 64, 32, 32, 0, 0, 0, 7]);
        let mut p1 = page(&head);
        key.encrypt_page(1, &mut p1, l, &nonce).unwrap();
        assert_eq!(sha(&p1), "8d2e3d590b28a46fe10c8f08cfc34cac5c2b02c6299b93ac463d72c151236c58");
        assert!(key.opens(&p1, l));

        let mut p5 = page(&[]);
        Key::from_secret(b"aes256:longer-secret").unwrap().encrypt_page(5, &mut p5, l, &nonce).unwrap();
        assert_eq!(sha(&p5), "c7debcd824023687872f23ae3d164e9f152e26efb46c6243fd2c315b456b44f5");
    }

    #[test]
    fn round_trip_for_every_page_size() {
        let key = Key::from_secret(b"aes128:secret").unwrap();
        for shift in 9..=16 {
            let l = layout(1 << shift);
            for pgno in [1, 2, 70000] {
                let plain = plain_page(pgno, l);
                let mut page = plain.clone();
                let nonce: Nonce = std::array::from_fn(|i| (i as u32 * 31 + pgno) as u8);
                key.encrypt_page(pgno, &mut page, l, &nonce).unwrap();
                assert_ne!(page[..16], plain[..16]);
                assert_eq!(l.nonce(&page), nonce);
                if pgno == 1 {
                    assert_eq!(page[PAGE1_OPEN], plain[PAGE1_OPEN], "page 1 keeps bytes 16-23 open");
                    assert_eq!(Layout::from_header(&page).unwrap(), l);
                    assert!(key.opens(&page, l));
                }
                key.decrypt_page(pgno, &mut page, l).unwrap();
                assert_eq!(page[..l.usable()], plain[..l.usable()], "page {pgno} of {}", l.page_size);
            }
        }
    }

    /// The codec XORs the whole usable part of page 1 with the stream, then XORs bytes 16-23 once more:
    /// the change counter (24-27) is encrypted, and after decryption it equals its copy in 92-95.
    #[test]
    fn page1_decrypts_the_change_counter() {
        let key = Key::from_secret(b"aes128:secret").unwrap();
        let l = layout(4096);
        let mut plain = plain_page(1, l);
        plain[24..28].copy_from_slice(&0x0102_0304u32.to_be_bytes());
        plain[92..96].copy_from_slice(&0x0102_0304u32.to_be_bytes());
        let nonce: Nonce = [7; NONCE_LEN];
        let mut stream = vec![0u8; l.usable()];
        key.apply(1, &nonce, &mut stream);
        let mut page = plain.clone();
        page[..l.usable()].iter_mut().zip(&stream).for_each(|(b, s)| *b ^= s);
        page[16..24].iter_mut().zip(&stream[16..24]).for_each(|(b, s)| *b ^= s);
        page[l.usable()..l.usable() + NONCE_LEN].copy_from_slice(&nonce);
        assert_eq!(page[16..24], plain[16..24]);
        assert_ne!(page[24..28], plain[24..28], "the change counter is encrypted");

        key.decrypt_page(1, &mut page, l).unwrap();
        assert_eq!(page[24..28], page[92..96]);
        assert_eq!(page[..l.usable()], plain[..l.usable()]);
    }

    #[test]
    fn the_page_number_and_nonce_are_part_of_the_stream() {
        let key = Key::from_secret(b"aes128:secret").unwrap();
        let l = layout(512);
        let enc = |pgno, nonce: &Nonce| {
            let mut p = vec![0u8; 512];
            key.encrypt_page(pgno, &mut p, l, nonce).unwrap();
            p[..l.usable()].to_vec()
        };
        assert_ne!(enc(2, &[0; 12]), enc(3, &[0; 12]));
        assert_ne!(enc(2, &[0; 12]), enc(2, &[1; 12]));
    }

    #[test]
    fn wrong_key_does_not_open() {
        let l = layout(4096);
        let mut page = plain_page(1, l);
        Key::from_secret(b"aes128:secret").unwrap().encrypt_page(1, &mut page, l, &[9; 12]).unwrap();
        assert!(!Key::from_secret(b"aes128:other").unwrap().opens(&page, l));
        assert!(!Key::from_secret(b"aes256:secret").unwrap().opens(&page, l));
        assert!(!Key::from_secret(b"aes128:secret").unwrap().opens(&page[..512], l));
    }

    #[test]
    fn layout_from_the_header() {
        let head = |size: u16, reserve: u8| {
            let mut h = vec![0u8; 28];
            h[16..18].copy_from_slice(&size.to_be_bytes());
            h[20] = reserve;
            h
        };
        assert_eq!(Layout::from_header(&head(4096, 12)).unwrap(), layout(4096));
        assert_eq!(Layout::from_header(&head(1, 32)).unwrap(), Layout { page_size: 65536, reserve: 32 });
        let err = |h: &[u8]| Layout::from_header(h).unwrap_err().to_string();
        // a database Viber converted from an open one (spec 016 FR-012)
        assert_eq!(Layout::from_header(&head(4096, 0)).unwrap(), Layout { page_size: 4096, reserve: 0 });
        assert_eq!(Layout::from_header(&head(4096, 4)).unwrap(), Layout { page_size: 4096, reserve: 4 });
        assert!(err(&head(1000, 12)).contains("page size 1000"));
        assert!(err(&head(256, 12)).contains("page size 256"));
        assert!(err(&head(512, 40)).contains("reserve 40"));
        assert!(err(&[0; 20]).contains("too short"));
    }

    #[test]
    fn a_short_reserve_gives_a_padded_nonce() {
        let key = Key::from_secret(b"aes128:secret").unwrap();
        for reserve in [0, 4] {
            let l = Layout { page_size: 1024, reserve };
            assert!(!l.has_nonce());
            let plain = plain_page(3, l);
            let mut page = plain.clone();
            key.encrypt_page(3, &mut page, l, &[7; 12]).unwrap();
            // IV = page number + the bytes of the reserve, zeros for the rest
            let mut iv = [0u8; 16];
            iv[..4].copy_from_slice(&3u32.to_le_bytes());
            iv[4..4 + reserve].fill(7);
            let mut expected = plain.clone();
            let KeyBytes::Aes128(k) = &key.0 else { unreachable!() };
            Ofb::<Aes128>::new(k.into(), &iv.into()).apply_keystream(&mut expected[..l.usable()]);
            expected[l.usable()..].copy_from_slice(&page[l.usable()..]);
            assert!(page == expected, "reserve {reserve}: encrypted");
            key.decrypt_page(3, &mut page, l).unwrap();
            assert!(page[..l.usable()] == plain[..l.usable()], "reserve {reserve}: decrypted");
            assert!(page[l.usable()..].iter().all(|&b| b == 7), "reserve {reserve}: the nonce stays");
        }
        assert!(layout(4096).has_nonce());
    }

    #[test]
    fn the_plain_key_opens_only_an_open_database() {
        let l = Layout { page_size: 1024, reserve: 0 };
        let mut page = plain_page(1, l);
        let open = page.clone();
        assert!(Key::plain().opens(&page, l));
        Key::plain().decrypt_page(1, &mut page, l).unwrap();
        assert_eq!(page, open, "nothing to decrypt");
        Key::from_secret(b"aes128:secret").unwrap().encrypt_page(1, &mut page, l, &[0; 12]).unwrap();
        assert!(!Key::plain().opens(&page, l));
        assert_eq!(format!("{:?}", Key::plain()), "Key(none)");
    }

    #[test]
    fn lock_byte_page() {
        assert_eq!(layout(4096).lock_page(), 262_145);
        assert_eq!(layout(65536).lock_page(), 16_385);
        assert_eq!(layout(512).lock_page(), 2_097_153);
    }

    #[test]
    fn short_page_is_an_error() {
        let key = Key::from_secret(b"aes128:secret").unwrap();
        let mut page = vec![0u8; 100];
        let err = key.decrypt_page(7, &mut page, layout(512)).unwrap_err().to_string();
        assert_eq!(err, "page 7: 100 bytes instead of 512");
    }
}
