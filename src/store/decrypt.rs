//! The account database for the commands (spec 001): the key that opens viber.db (research R2), the
//! cache brought up to the live database (cache/) and the copy `decrypt -o` writes (research R8).

use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use crate::base::error::{Result, fail};
use crate::store::cache::{self, Cache, Source, Sync, SyncReport};
use crate::store::keys;
use crate::store::live::Snapshot;
use crate::store::profile::{Account, Profile};
use crate::store::see::{Key, SQLITE_MAGIC};

/// The cache of an account, synced for this command.
#[derive(Debug)]
pub struct Decrypted {
    pub cache: Cache,
    /// the key scheme that opened viber.db: explicit, machine-id, username
    pub key_scheme: &'static str,
    pub report: SyncReport,
}

impl Decrypted {
    pub fn path(&self) -> &Path {
        &self.cache.db
    }

    /// The warning for stderr when the previous cache answered.
    pub fn lag(&self) -> Option<String> {
        (self.report.sync == Sync::Stale).then(|| lag_warning(&self.report))
    }
}

/// Finds the key of the account and brings its cache to the state of viber.db; `refresh` builds the
/// cache anew. When Viber kept writing, the previous cache answers (`Decrypted::lag`).
/// Commands open their SQLite connection to the cache only after this: a sync must not run while this
/// process has the cache open (cache/update.rs, write_changes).
pub fn decrypt(profile: &Profile, account: &Account, explicit_key: Option<&str>, refresh: bool) -> Result<Decrypted> {
    decrypt_in(&crate::store::cache::default_dir(), profile, account, explicit_key, refresh)
}

pub fn decrypt_in(
    cache_dir: &Path,
    profile: &Profile,
    account: &Account,
    explicit_key: Option<&str>,
    refresh: bool,
) -> Result<Decrypted> {
    let session = Session::new(cache_dir, profile, account, explicit_key)?;
    let report = session.sync(refresh)?;
    Ok(Decrypted { cache: session.cache, key_scheme: session.scheme, report })
}

/// Why a sync answered with the previous cache, for stderr.
pub fn lag_reason(report: &SyncReport) -> &'static str {
    report.lag.map_or("the cache was not synced", |l| l.warning())
}

/// "viberdb: <why>; the data may lag behind (cache of <time>)".
pub fn lag_warning(report: &SyncReport) -> String {
    format!("viberdb: {}; the data may lag behind (cache of {})", lag_reason(report), report.synced)
}

/// The cache of an account synced again and again (`watch`, `events --wait`): the key is found once.
pub struct Session {
    pub cache: Cache,
    db: PathBuf,
    key: Key,
    /// the key scheme that opened viber.db
    pub scheme: &'static str,
}

impl Session {
    pub fn new(cache_dir: &Path, profile: &Profile, account: &Account, explicit_key: Option<&str>) -> Result<Session> {
        let (scheme, key) = find_key(profile, account, explicit_key)?;
        Ok(Session { cache: Cache::new(cache_dir, &account.id), db: account.db.clone(), key, scheme })
    }

    /// Brings the cache to the state of viber.db; a stale answer is only in the report (no warning).
    /// The caller must not have the cache or its journal open (cache/update.rs, write_changes).
    pub fn sync(&self, refresh: bool) -> Result<SyncReport> {
        cache::sync(&self.cache, &Source { db: &self.db, key: &self.key, scheme: self.scheme }, refresh)
    }
}

/// The first key candidate (`--key`, machine-id, username) that opens page 1 of viber.db. Page 1 is read
/// again once before giving up: Viber may have been writing it.
pub fn find_key(profile: &Profile, account: &Account, explicit: Option<&str>) -> Result<(&'static str, Key)> {
    // the SID of the current Windows user: the key of profiles made by Windows Viber 21.6-26.0, which they
    // keep after updates (spec 016 FR-010)
    let sid = crate::base::platform::user_sid().unwrap_or_default();
    let users = [profile.owner(), env::var("USER").unwrap_or_default(), sid];
    let ts = account.timestamp_text();
    let candidates = keys::candidates(&profile.machine_id(), ts.as_deref(), &users, explicit);
    for attempt in 0..2 {
        let snap = Snapshot::open(&account.db)?;
        let layout = snap.layout();
        let mut page1 = vec![0u8; layout.page_size];
        snap.page(1, &mut page1)?;
        // an open database (a profile of an old Viber the server never had converted): no key (FR-002)
        if !snap.encrypted() {
            return Ok(("plain", Key::plain()));
        }
        for (scheme, hexkey) in &candidates {
            if let Some(key) = Key::from_hex(hexkey).filter(|k| k.opens(&page1, layout)) {
                return Ok((scheme, key));
            }
        }
        if attempt == 0 {
            sleep(Duration::from_millis(100));
        }
    }
    let mut hint = String::new();
    if !account.activated() {
        hint = format!(
            "\nconfig.db of the profile has no activation time of the account {}, and the key of a current Viber \
             cannot be made without it: put the config.db this viber.db was used with into {}, or pass the key with \
             --key HEX (a database of an old Viber: --user NAME, the login name of its owner).",
            account.id,
            profile.path.display()
        );
    } else if !profile.is_copy() && !profile.machine_id_given() && !profile.is_default_location() {
        hint = format!(
            "\nFor a profile copied from another machine put the machine id of that machine into \
             {}/machine-id or pass --machine-id (Linux: /etc/machine-id, macOS: IOPlatformUUID from \
             `ioreg -rd1 -c IOPlatformExpertDevice`, Windows: MachineGuid under \
             HKLM\\SOFTWARE\\Microsoft\\Cryptography).",
            profile.path.display()
        );
    }
    let mut tried: Vec<&str> = candidates.iter().map(|c| c.0).collect();
    tried.dedup();
    let tried = if tried.is_empty() { "nothing".to_string() } else { tried.join(", ") };
    fail(format!("no key opened {} (tried: {tried}){hint}", account.db.display()))
}

fn is_sqlite(p: &Path) -> bool {
    let mut head = [0u8; 16];
    File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == SQLITE_MAGIC
}

/// Refuses an output file of `decrypt -o` inside the Viber profile (the encrypted viber.db is there),
/// a directory, and an existing file that is not an SQLite database (unless `force`).
pub fn check_output(profile: &Profile, out: &Path, force: bool) -> Result<()> {
    // the existing directory of the target resolved, the file name kept: symlinks and .. do not hide it
    let parent = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let real_dir = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let real_profile = fs::canonicalize(&profile.path).unwrap_or_else(|_| profile.path.clone());
    if real_dir.starts_with(&real_profile) {
        return fail(format!(
            "{} is inside the Viber profile {}: viberdb never writes there; choose another file",
            out.display(),
            profile.path.display()
        ));
    }
    if out.is_dir() {
        return fail(format!("{} is a directory", out.display()));
    }
    if out.exists() && !force && !is_sqlite(out) {
        return fail(format!("{} exists and is not an SQLite database; pass --force to replace it", out.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use rusqlite::Connection;
    use std::path::PathBuf;

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    /// A profile with config.db and one account whose viber.db is encrypted with the machine-id scheme
    /// of `machine_id`.
    fn profile(root: &Path, machine_id: &str) -> PathBuf {
        let dir = root.join("profile");
        fs::create_dir_all(dir.join("375000000001")).unwrap();
        Connection::open(dir.join("config.db"))
            .unwrap()
            .execute_batch(
                "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
                 insert into Accounts values ('375000000001', 'Me', 1700000000, 1);",
            )
            .unwrap();
        let plain = root.join("plain.db");
        sample::plain_db(&plain, 4096, "create table t(a); insert into t values (1), (2);");
        let key = sample::key_of_hexkey(&keys::machine_id_key(machine_id, "1700000000"));
        let enc = sample::encrypt_db_with(&key, &fs::read(&plain).unwrap());
        fs::write(dir.join("375000000001").join("viber.db"), enc).unwrap();
        dir
    }

    fn open(dir: &Path, machine_id: Option<&str>, user: Option<&str>) -> (Profile, Account) {
        let p = Profile::new(Some(dir.to_str().unwrap()), machine_id, user, None).unwrap();
        let a = p.account(None).unwrap();
        (p, a)
    }

    #[test]
    fn the_key_of_the_machine_id_scheme_opens_the_database() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        let (p, a) = open(&dir, Some("abc123"), Some("nobody"));
        assert_eq!(find_key(&p, &a, None).unwrap().0, "machine-id");
        let got = decrypt_in(&d.path().join("cache"), &p, &a, None, false).unwrap();
        assert_eq!((got.key_scheme, got.report.sync, got.report.rebuilt), ("machine-id", Sync::Fresh, true));
        let con = Connection::open(got.path()).unwrap();
        assert_eq!(con.query_row("select count(*) from t", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
        drop(con);
        let again = decrypt_in(&d.path().join("cache"), &p, &a, None, false).unwrap();
        assert_eq!(again.report.sync, Sync::Current);
        let refreshed = decrypt_in(&d.path().join("cache"), &p, &a, None, true).unwrap();
        assert!(refreshed.report.rebuilt);
    }

    #[test]
    fn explicit_key_comes_first() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        let (p, a) = open(&dir, Some("abc123"), Some("nobody"));
        let hexkey = keys::machine_id_key("abc123", "1700000000");
        assert_eq!(find_key(&p, &a, Some(&hexkey)).unwrap().0, "explicit");
        // a wrong explicit key does not stop the search
        assert_eq!(find_key(&p, &a, Some("00")).unwrap().0, "machine-id");
    }

    #[test]
    fn the_username_scheme() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        let plain = d.path().join("plain.db");
        let key = sample::key_of_hexkey(&keys::username_key("alice"));
        let enc = sample::encrypt_db_with(&key, &fs::read(&plain).unwrap());
        fs::write(dir.join("375000000001").join("viber.db"), enc).unwrap();
        let (p, a) = open(&dir, Some("other"), Some("alice"));
        assert_eq!(find_key(&p, &a, None).unwrap().0, "username");
    }

    #[test]
    fn no_key_names_the_schemes_and_the_machine_id() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        let (p, a) = open(&dir, None, Some("nobody"));
        let err = find_key(&p, &a, Some("00")).unwrap_err().to_string();
        let head = format!("no key opened {} (tried: explicit, ", a.db.display());
        assert!(err.starts_with(&head) && err.contains("username"), "{err}");
        assert!(err.contains("put the machine id of that machine") && err.contains("--machine-id"), "{err}");
        assert!(!err.contains(&keys::machine_id_key("abc123", "1700000000")), "the key is never shown");
        // with the id given, no hint: the id was wrong
        let (p, a) = open(&dir, Some("other"), Some("nobody"));
        assert!(!find_key(&p, &a, None).unwrap_err().to_string().contains("put the machine id"));
    }

    /// config.db made anew has no record of the account: its directory names it (001 FR-019).
    #[test]
    fn an_account_config_db_does_not_know_opens_with_its_key() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        fs::create_dir_all(dir.join("Backgrounds")).unwrap();
        fs::create_dir_all(dir.join("375000000002")).unwrap();
        Connection::open(dir.join("config.db")).unwrap().execute_batch("delete from Accounts").unwrap();
        let (p, a) = open(&dir, Some("abc123"), Some("nobody"));
        assert_eq!(
            (a.id.as_str(), &a.timestamp, p.accounts().unwrap().len()),
            ("375000000001", &serde_json::Value::Null, 1)
        );
        let hexkey = keys::machine_id_key("abc123", "1700000000");
        assert_eq!(find_key(&p, &a, Some(&hexkey)).unwrap().0, "explicit");
        let err = find_key(&p, &a, None).unwrap_err().to_string();
        assert!(err.contains("no activation time of the account 375000000001") && err.contains("--key HEX"), "{err}");
        // one more account, known to config.db and with a database: the other only when asked for by its number
        Connection::open(dir.join("config.db"))
            .unwrap()
            .execute_batch("insert into Accounts values ('375000000002', 'Work', 1700000000, 1)")
            .unwrap();
        fs::copy(&a.db, dir.join("375000000002").join("viber.db")).unwrap();
        assert_eq!(p.accounts().unwrap().len(), 1);
        assert_eq!(p.account(None).unwrap().id, "375000000002");
        assert_eq!(p.account(Some("+375000000001")).unwrap().id, "375000000001");
        assert!(p.account(Some("375000000003")).is_err());
    }

    #[test]
    fn a_copied_profile_takes_its_machine_id_file() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        write(&dir.join("machine-id"), "abc123\n");
        let (p, a) = open(&dir, None, Some("nobody"));
        assert_eq!(find_key(&p, &a, None).unwrap().0, "machine-id");
    }

    /// Viber for Windows keys the database with MachineGuid without dashes; the GUID as the registry shows
    /// it opens it too.
    #[test]
    fn a_machine_guid_with_dashes_opens_the_database() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "0123456789abcdef0123456789abcdef");
        let (p, a) = open(&dir, Some("01234567-89ab-cdef-0123-456789abcdef"), Some("nobody"));
        assert_eq!(find_key(&p, &a, None).unwrap().0, "machine-id");
        write(&dir.join("machine-id"), "{01234567-89ab-cdef-0123-456789abcdef}\n");
        let (p, a) = open(&dir, None, Some("nobody"));
        assert_eq!(find_key(&p, &a, None).unwrap().0, "machine-id");
    }

    #[test]
    fn a_plain_viber_db_needs_no_key() {
        let d = tempfile::tempdir().unwrap();
        let dir = profile(d.path(), "abc123");
        let db = dir.join("375000000001").join("viber.db");
        fs::remove_file(&db).unwrap();
        Connection::open(&db).unwrap().execute_batch("create table t(a); insert into t values (42)").unwrap();
        let (p, a) = open(&dir, Some("abc123"), None);
        let (scheme, key) = find_key(&p, &a, Some("00")).unwrap();
        assert_eq!((scheme, key.is_plain()), ("plain", true), "an open database, whatever key is given");
        let got = decrypt_in(&d.path().join("cache"), &p, &a, None, false).unwrap();
        assert_eq!((got.key_scheme, got.report.rebuilt), ("plain", true));
        let n: i64 = Connection::open(got.path()).unwrap().query_row("select a from t", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 42);
    }

    #[test]
    fn output_never_inside_the_profile_nor_over_other_files() {
        let d = tempfile::tempdir().unwrap();
        let prof_dir = profile(d.path(), "abc123");
        let profile = Profile::new(Some(prof_dir.to_str().unwrap()), Some("0"), None, None).unwrap();
        let inside = prof_dir.join("375000000001").join("plain.db");
        assert!(check_output(&profile, &inside, true).unwrap_err().to_string().contains("inside the Viber profile"));
        let sneaky = d.path().join("elsewhere").join("..").join("profile").join("plain.db");
        fs::create_dir(d.path().join("elsewhere")).unwrap();
        assert!(check_output(&profile, &sneaky, true).is_err(), ".. does not hide the profile");
        let notes = d.path().join("notes.txt");
        write(&notes, "my notes");
        assert!(check_output(&profile, &notes, false).unwrap_err().to_string().contains("--force"));
        assert!(check_output(&profile, &notes, true).is_ok());
        let old_copy = d.path().join("old.db");
        Connection::open(&old_copy).unwrap().execute_batch("create table t(a)").unwrap();
        assert!(check_output(&profile, &old_copy, false).is_ok(), "an earlier copy is replaced");
        assert!(check_output(&profile, &d.path().join("new.db"), false).is_ok());
        assert!(check_output(&profile, d.path(), true).is_err(), "a directory");
    }
}
