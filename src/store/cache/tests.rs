use std::collections::BTreeSet;
use std::time::UNIX_EPOCH;

use rusqlite::{Connection, OpenFlags};

use super::copy::fingerprint_file;
use super::pages::read_counter;
use super::update::{sync_with, unchanged_since};
use super::*;
use crate::base::error::fail;
use crate::base::paths::{show, with_suffix};
use crate::sample::{self, WalWriter};
use crate::store::live::{self, State};
use crate::store::see::Layout;

/// A live profile with an encrypted viber.db, the plain database it comes from (the reference) and
/// a cache directory.
pub(super) struct Fixture {
    _dir: tempfile::TempDir,
    plain: PathBuf,
    live: PathBuf,
    enc_db: Vec<u8>,
    wal: Option<WalWriter>,
    pub(super) cache: Cache,
    key: Key,
    kind: Kind,
}

/// The format of the live database (spec 016): SEE with a reserve of 12 as new profiles have, SEE with
/// reserve 0 (converted in place from an open database), an open one, and an open one with spare bytes at the end
/// of its pages, as an encrypted one has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    See,
    See0,
    Plain,
    PlainSpare,
}

impl Kind {
    fn reserve(self) -> usize {
        if matches!(self, Kind::See | Kind::PlainSpare) { sample::RESERVE } else { 0 }
    }

    /// How the WAL frames are written: encrypted with this reserve, or open.
    fn wal_reserve(self) -> Option<usize> {
        matches!(self, Kind::See | Kind::See0).then_some(self.reserve())
    }

    fn live_db(self, plain: &[u8]) -> Vec<u8> {
        match self.wal_reserve() {
            Some(r) => sample::encrypt_db_reserve(&sample::aes_key(), plain, r),
            None => plain.to_vec(),
        }
    }

    fn key(self) -> Key {
        if self.wal_reserve().is_none() { Key::plain() } else { Key::from_secret(sample::SECRET).unwrap() }
    }
}

const ROWS: &str = "CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT);
    WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300)
    INSERT INTO t SELECT i, printf('%0200d', i) FROM n;";

fn fixture(page_size: u32) -> Fixture {
    fixture_with(page_size, ROWS)
}

pub(super) fn fixture_with(page_size: u32, sql: &str) -> Fixture {
    fixture_of(Kind::See, page_size, sql)
}

pub(super) fn fixture_of(kind: Kind, page_size: u32, sql: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let plain = dir.path().join("plain.db");
    sample::plain_db_with_reserve(&plain, page_size, kind.reserve(), sql);
    let enc_db = kind.live_db(&fs::read(&plain).unwrap());
    let live = sample::write_live(&dir.path().join("profile"), &enc_db, None);
    let cache = Cache::new(&dir.path().join("cache"), "375000000001");
    Fixture { _dir: dir, plain, live, enc_db, wal: None, cache, key: kind.key(), kind }
}

pub(super) fn quiet<'a>() -> Hooks<'a> {
    Hooks { pause: Box::new(|_| {}), ..Hooks::default() }
}

impl Fixture {
    pub(super) fn src(&self) -> Source<'_> {
        Source { db: &self.live, key: &self.key, scheme: "machine-id" }
    }

    pub(super) fn sync(&self) -> SyncReport {
        sync_with(&self.cache, &self.src(), false, &mut quiet()).unwrap()
    }

    /// Viber commits `steps` into its WAL (after a checkpoint of the previous WAL); returns the pages
    /// the committed frames touch.
    pub(super) fn viber_writes(&mut self, steps: &[&str]) -> usize {
        if let Some(w) = self.wal.take() {
            self.enc_db = w.checkpoint(&self.enc_db);
        }
        let (_, plain_wal) = sample::plain_wal(&self.plain, steps);
        let w = sample::rewrite_wal(&sample::aes_key(), &plain_wal, self.kind.wal_reserve());
        sample::write_live(self.live.parent().unwrap(), &self.enc_db, Some(&w.bytes()));
        let last = w.frames.iter().rposition(|f| f.2 != 0).unwrap();
        let touched: BTreeSet<u32> = w.frames[..=last].iter().map(|f| f.0).collect();
        self.wal = Some(w);
        touched.len()
    }

    /// A checkpoint with TRUNCATE: the WAL goes into the file and is gone.
    pub(super) fn viber_checkpoints(&mut self) {
        if let Some(w) = self.wal.take() {
            self.enc_db = w.checkpoint(&self.enc_db);
        }
        sample::write_live(self.live.parent().unwrap(), &self.enc_db, None);
    }

    /// The cache is a sound SQLite file with the rows of the reference.
    pub(super) fn check(&self) {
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
        assert_eq!(bytes[18..21], [1, 1, self.kind.reserve() as u8], "rollback journal, the reserve of the source");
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
            seen.push(con.query_row("SELECT count(*) FROM t", [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string()));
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
    let page_of = |db: &Path, pgno: u32| fs::read(db).unwrap()[(pgno as usize - 1) * 512..pgno as usize * 512].to_vec();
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
        encrypted: true,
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
    assert_eq!(fingerprint_file(&copy, true).unwrap(), first, "a copy has the pages of the cache");
    f.viber_checkpoints();
    f.sync();
    assert_eq!(fingerprint(&f.cache).unwrap(), first, "other files, the same pages");
    f.viber_writes(&["UPDATE t SET v = 'x' WHERE id = 3"]);
    f.sync();
    assert_ne!(fingerprint(&f.cache).unwrap(), first);
}

#[test]
fn the_fingerprint_of_a_database_without_nonces_follows_its_pages() {
    // a plain cache or one of reserve 0 has no nonce at the end of its pages (spec 016; backup failed with
    // "unexpected end of file" on such profiles)
    for kind in [Kind::Plain, Kind::PlainSpare, Kind::See0] {
        let mut f = fixture_of(kind, 4096, ROWS);
        f.sync();
        let first = fingerprint(&f.cache).unwrap();
        let copy = f.cache.dir.join("copy.db");
        copy_to(&f.cache, &copy).unwrap();
        assert_eq!(
            fingerprint_file(&copy, kind == Kind::See0).unwrap(),
            first,
            "{kind:?}: a copy has the pages of the cache"
        );
        f.viber_checkpoints();
        f.sync();
        assert_eq!(fingerprint(&f.cache).unwrap(), first, "{kind:?}: other files, the same pages");
        f.viber_writes(&["UPDATE t SET v = 'x' WHERE id = 3"]);
        f.sync();
        assert_ne!(fingerprint(&f.cache).unwrap(), first, "{kind:?}");
    }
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

#[test]
fn databases_without_nonces_sync_by_the_hashes_of_their_pages() {
    for kind in [Kind::Plain, Kind::See0] {
        let mut f = fixture_of(kind, 4096, ROWS);
        let r = f.sync();
        assert!(r.rebuilt, "{kind:?}");
        f.check();
        let meta = f.cache.load_meta().unwrap();
        assert_eq!((meta.encrypted, meta.reserve), (kind != Kind::Plain, 0), "{kind:?}");
        assert_eq!(fs::metadata(&f.cache.hashes).unwrap().len(), u64::from(r.pages) * 8, "{kind:?}");

        let touched = f.viber_writes(&["UPDATE t SET v = 'changed' WHERE id = 7"]);
        let r = f.sync();
        assert_eq!((r.sync, r.rebuilt, r.rewritten as usize), (Sync::Fresh, false, touched), "{kind:?}");
        f.check();
        f.viber_writes(&["INSERT INTO t SELECT id + 1000, v FROM t", "DELETE FROM t WHERE id < 100"]);
        let r = f.sync();
        assert!(!r.rebuilt && r.added > 0, "{kind:?}: {r:?}");
        f.check();

        // a checkpoint moves the pages, their bytes stay: nothing is written
        let db = fs::read(&f.cache.db).unwrap();
        f.viber_checkpoints();
        assert_eq!((f.sync().sync, fs::read(&f.cache.db).unwrap()), (Sync::Current, db), "{kind:?}");

        // without its hashes the cache is built anew
        fs::remove_file(&f.cache.hashes).unwrap();
        f.viber_writes(&["UPDATE t SET v = 'again' WHERE id = 200"]);
        assert!(f.sync().rebuilt, "{kind:?}");
        f.check();
    }
    let f = fixture(4096);
    f.sync();
    assert!(!f.cache.hashes.exists(), "a database with nonces needs no hashes");
}

#[test]
fn an_open_database_converted_by_viber_builds_the_cache_anew() {
    // spec 016 FR-009: Viber encrypts the open database in place (reserve 0) or replaces it
    let mut f = fixture_of(Kind::Plain, 4096, ROWS);
    f.sync();
    f.enc_db = Kind::See0.live_db(&fs::read(&f.plain).unwrap());
    sample::write_live(f.live.parent().unwrap(), &f.enc_db, None);
    f.key = Kind::See0.key();
    f.kind = Kind::See0;
    let r = f.sync();
    assert!(r.rebuilt, "{r:?}");
    f.check();
    assert!(f.cache.load_meta().unwrap().encrypted);
    assert!(f.cache.hashes.exists());

    // and a new SEE file with a reserve of 12 (a copy, a key change, a rename)
    let mut g = fixture_of(Kind::See0, 4096, ROWS);
    g.sync();
    g.enc_db = Kind::See.live_db(&{
        let p = g.plain.with_extension("12.db");
        sample::plain_db(&p, 4096, ROWS);
        fs::read(&p).unwrap()
    });
    sample::write_live(g.live.parent().unwrap(), &g.enc_db, None);
    g.kind = Kind::See;
    let r = g.sync();
    assert!(r.rebuilt, "{r:?}");
    assert!(!g.cache.hashes.exists(), "nonces again");
    assert_eq!(g.cache.load_meta().unwrap().reserve, 12);
}

/// Issue #280: one descriptor of a cache file per process, kept; a file put in its place gets its own.
#[cfg(unix)]
#[test]
fn the_descriptor_of_the_cache_is_kept_for_the_process() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("375000000001.db");
    fs::write(&path, b"one").unwrap();
    let a = super::kept(&path).unwrap();
    let b = super::kept(&path).unwrap();
    assert!(std::sync::Arc::ptr_eq(&a, &b), "the same file: the same descriptor");
    let other = dir.path().join("new.db");
    fs::write(&other, b"two").unwrap();
    fs::rename(&other, &path).unwrap();
    let c = super::kept(&path).unwrap();
    assert!(!std::sync::Arc::ptr_eq(&a, &c), "a file built anew: its own descriptor");
    let mut buf = [0u8; 3];
    crate::store::io::read_at(&c, &mut buf, 0).unwrap();
    assert_eq!(&buf, b"two");
    crate::store::io::read_at(&a, &mut buf, 0).unwrap();
    assert_eq!(&buf, b"one", "the old one stays open on the old file");
}
