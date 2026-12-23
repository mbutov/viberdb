//! `viberdb backup DIR` and `--backup DIR` on a synthetic Viber profile (spec 002): the built binary, an
//! encrypted viber.db with its WAL, files of messages and avatars next to it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[allow(dead_code)]
#[path = "../src/keys.rs"]
mod keys;
#[path = "support/sample.rs"]
mod sample;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");
const PHONE: &str = "375000000001";
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";
const TIMESTAMP: &str = "1700000000";

/// The owner (1), Alice (2), Bob (3); a direct chat with Alice (10), a group (20) and a community (30);
/// three messages with Alice, one in the group. Viber 29.x layout with the columns the backup uses.
const HISTORY: &str = "
    create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT,
                         DownloadID TEXT);
    create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER,
                          IconID TEXT);
    create table ChatRelation(ChatID INTEGER, ContactID INTEGER, PGRole INTEGER);
    create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER NOT NULL,
                        Direction INTEGER NOT NULL, ChatID INTEGER, ContactID INTEGER, Token INTEGER NOT NULL,
                        MessageType INTEGER, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
    create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, ChatID INTEGER NOT NULL,
                           MessageToken INTEGER NOT NULL, ContactID INTEGER, ReactionType TEXT NOT NULL,
                           TimeStamp INTEGER NOT NULL, Token INTEGER NOT NULL DEFAULT 0,
                           UNIQUE (ChatID, MessageToken, ContactID));
    create table Versions(VersionNumber TEXT, TimeStamp INT);
    create table Settings(Title TEXT, Value TEXT);
    create trigger remove_event after delete on Events begin
        delete from Reactions where MessageToken = old.Token;
    end;
    insert into Versions values ('83.0.0.0', 2);
    insert into Settings values ('ViberVersion', '29.7.0.15');
    insert into Contact values (1, 'Me', '', '+375000000001', 'mid-me', null),
                               (2, 'Alice', '', '+375000000002', 'mid-alice', 'av-alice'),
                               (3, 'Bob', '', '+375000000003', 'mid-bob', null);
    insert into ChatInfo values (10, '', null, 0, 255, null), (20, 'Family', 7001, 4, 255, 'icon-family'),
                                (30, 'News', 7002, 4, 3, null);
    insert into ChatRelation values (10, 1, 1), (10, 2, 1), (20, 1, 2), (20, 2, 1), (20, 3, 1), (30, 1, 1);
    insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                       PayloadPath, ThumbnailPath) values
        (1, 1765000000000, 0, 10, 2, 1000, 1, 'Привет', null, '', ''),
        (2, 1765000060000, 0, 10, 2, 1001, 1, 'hi', null, '', ''),
        (3, 1765000120000, 1, 10, 1, 1002, 1, 'ПРИВЕТ всем', null, '', ''),
        (4, 1765000180000, 0, 20, 3, 1003, 1, 'family news', null, '', '');";

struct Viber {
    dir: tempfile::TempDir,
    profile: PathBuf,
    plain: PathBuf,
    key: [u8; 16],
    enc_db: Vec<u8>,
    wal: Option<sample::WalWriter>,
}

impl Viber {
    fn new() -> Viber {
        Viber::with_history(HISTORY)
    }

    fn with_history(history: &str) -> Viber {
        let dir = tempfile::tempdir().unwrap();
        let profile = dir.path().join("ViberPC");
        fs::create_dir_all(profile.join(PHONE)).unwrap();
        rusqlite::Connection::open(profile.join("config.db"))
            .unwrap()
            .execute_batch(&format!(
                "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
                 insert into Accounts values ('{PHONE}', 'Me', {TIMESTAMP}, 1);"
            ))
            .unwrap();
        fs::write(profile.join("machine-id"), format!("{MACHINE_ID}\n")).unwrap();
        fs::create_dir(dir.path().join("backup")).unwrap();
        let plain = dir.path().join("plain.db");
        sample::plain_db(&plain, 4096, history);
        let key = sample::key_of_hexkey(&keys::machine_id_key(MACHINE_ID, TIMESTAMP));
        let enc_db = sample::encrypt_db_with(&key, &fs::read(&plain).unwrap());
        let v = Viber { dir, profile, plain, key, enc_db, wal: None };
        v.write_live();
        v
    }

    fn write_live(&self) {
        sample::write_live(&self.profile.join(PHONE), &self.enc_db, self.wal.as_ref().map(|w| w.bytes()).as_deref());
    }

    /// Viber commits `sql` into its WAL (the previous WAL checkpointed first).
    fn writes(&mut self, sql: &str) {
        if let Some(w) = self.wal.take() {
            self.enc_db = w.checkpoint(&self.enc_db);
        }
        let (_, wal) = sample::plain_wal(&self.plain, &[sql]);
        self.wal = Some(sample::encrypt_wal_with(&self.key, &wal));
        self.write_live();
    }

    fn backup_dir(&self) -> PathBuf {
        self.dir.path().join("backup")
    }

    fn cache(&self) -> PathBuf {
        self.dir.path().join("cache")
    }

    /// viberdb with the cache in a directory of the test, without --profile.
    fn bare(&self, args: &[&str]) -> (i32, String, String) {
        let r = Command::new(BIN).args(args).env("XDG_CACHE_HOME", self.cache()).output().unwrap();
        let (out, err) = (String::from_utf8(r.stdout).unwrap(), String::from_utf8(r.stderr).unwrap());
        let hexkey = keys::machine_id_key(MACHINE_ID, TIMESTAMP);
        assert!(!out.contains(&hexkey) && !err.contains(&hexkey), "the key is never printed");
        (r.status.code().unwrap_or(-1), out, err)
    }

    /// viberdb on this profile.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let profile = self.profile.to_str().unwrap().to_string();
        self.bare(&[&["--profile", &profile], args].concat())
    }

    /// `backup` into the directory of the test; the summary records.
    fn backup(&self, more: &[&str]) -> Vec<Value> {
        let dir = self.backup_dir();
        let (rc, out, err) = self.run(&[&["--format", "json", "backup", dir.to_str().unwrap()], more].concat());
        assert_eq!((rc, err.as_str()), (0, ""), "{out}");
        out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    /// A command on the copy, without a profile and with another machine id.
    fn on_copy(&self, args: &[&str]) -> Vec<Value> {
        let dir = self.backup_dir();
        let (rc, out, err) = self.bare(
            &[&["--profile", "/nonexistent", "--machine-id", "other", "--backup", dir.to_str().unwrap()], args]
                .concat(),
        );
        assert_eq!(rc, 0, "{args:?}: {err}");
        out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn live(&self, args: &[&str]) -> Vec<Value> {
        let (rc, out, err) = self.run(args);
        assert_eq!(rc, 0, "{args:?}: {err}");
        out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn manifest(&self) -> Value {
        serde_json::from_str(&fs::read_to_string(self.backup_dir().join("viberdb-backup.json")).unwrap()).unwrap()
    }

    fn history(&self) -> PathBuf {
        let rel = self.manifest()["accounts"][0]["history"].as_str().unwrap().to_string();
        self.backup_dir().join(rel)
    }
}

/// Every file under `dir` with its size and modification time.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (u64, std::time::SystemTime)> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            if m.is_dir() {
                dirs.push(e.path());
            } else {
                out.insert(e.path(), (m.len(), m.modified().unwrap()));
            }
        }
    }
    out
}

fn texts(records: &[Value]) -> Vec<String> {
    records.iter().map(|m| m["text"].as_str().unwrap_or_default().to_string()).collect()
}

const NEW_MESSAGE: &str =
    "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
    values (5, 1765000240000, 0, 10, 2, 1004, 1, 'новое')";

#[test]
fn the_copy_reads_like_the_profile_without_it() {
    let v = Viber::new();
    let rows = v.backup(&[]);
    assert_eq!(rows.len(), 1);
    let r = &rows[0];
    assert_eq!(
        (r["account"].as_str(), r["messages"].as_i64(), r["new_messages"].as_i64()),
        (Some(PHONE), Some(4), Some(4))
    );
    for k in ["path", "state", "files", "missing_files", "deleted", "bytes"] {
        assert!(r.get(k).is_some(), "{k}: {r}");
    }
    assert!(v.backup_dir().join("README.txt").is_file());
    for args in [&["chats"][..], &["messages", "Alice"], &["search", "привет"], &["contacts"]] {
        let json = [&["--format", "json"][..], args].concat();
        assert_eq!(v.on_copy(&json), v.live(&json), "{args:?}");
    }
    // any SQLite program opens the history: no key, no Viber triggers, the tables of viberdb
    let con = rusqlite::Connection::open(v.history()).unwrap();
    let ok: String = con.query_row("pragma integrity_check", [], |r| r.get(0)).unwrap();
    let triggers: i64 =
        con.query_row("select count(*) from sqlite_master where type = 'trigger'", [], |r| r.get(0)).unwrap();
    let tables: i64 = con
        .query_row(
            "select count(*) from sqlite_master where name in ('ViberdbDeleted', 'ViberdbOrigin', 'ViberdbMembers')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!((ok.as_str(), triggers, tables), ("ok", 0, 3));
    drop(con);
    let (rc, out, err) = v.bare(&["--backup", v.backup_dir().to_str().unwrap(), "--format", "json", "info"]);
    assert_eq!(rc, 0, "{err}");
    let info: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((info["account"].as_str(), info["events"].as_i64()), (Some(PHONE), Some(4)), "{info}");
    assert_eq!((info["schema_version"].as_i64(), info["viber_version"].as_str()), (Some(83), Some("29.7.0.15")));
    let acc = &info["accounts"][0];
    assert_eq!(
        (acc["key_scheme"].as_str(), acc["messages"].as_i64(), acc["in_profile"].as_bool()),
        (Some("machine-id"), Some(4), Some(true))
    );
    assert!(info["machine"].is_string() && info["platform"].is_string() && info["viberdb"].is_string(), "{info}");
    let manifest = fs::read_to_string(v.backup_dir().join("viberdb-backup.json")).unwrap();
    assert!(!manifest.contains(MACHINE_ID), "the machine id is not written");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&v.backup_dir()), 0o700);
        for p in snapshot(&v.backup_dir()).keys() {
            assert_eq!(mode(p), 0o600, "{}", p.display());
            assert_eq!(mode(p.parent().unwrap()), 0o700, "{}", p.display());
        }
    }
}

#[test]
fn a_run_without_changes_writes_nothing() {
    let mut v = Viber::new();
    v.backup(&[]);
    let before = snapshot(&v.backup_dir());
    let rows = v.backup(&[]);
    assert_eq!((rows[0]["bytes"].as_i64(), rows[0]["new_messages"].as_i64()), (Some(0), Some(0)));
    assert_eq!(snapshot(&v.backup_dir()), before);

    v.writes(NEW_MESSAGE);
    let rows = v.backup(&[]);
    assert_eq!((rows[0]["messages"].as_i64(), rows[0]["new_messages"].as_i64()), (Some(5), Some(1)));
    assert!(v.history().ends_with("history-2.db"));
    assert!(!v.backup_dir().join(PHONE).join("history-1.db").exists(), "the previous generation is gone");
    assert_eq!(texts(&v.on_copy(&["--format", "json", "messages", "Alice"])).last().unwrap(), "новое");
}

#[test]
fn the_backup_directory_is_checked() {
    let v = Viber::new();
    let fails = |dir: &Path, more: &[&str], what: &str| {
        let (rc, out, err) = v.run(&[&["backup", dir.to_str().unwrap()], more].concat());
        assert_eq!((rc, out.as_str()), (1, ""), "{err}");
        assert!(err.contains(what), "{what}: {err}");
    };
    let missing = v.dir.path().join("not-mounted");
    fails(&missing, &[], "does not exist");
    assert!(!missing.exists(), "nothing is created");
    fails(&v.profile.join(PHONE), &["--force"], "inside the Viber profile");
    let foreign = v.dir.path().join("foreign");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("notes.txt"), "mine").unwrap();
    fails(&foreign, &[], "--force");
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 1);
    let (rc, _, err) = v.run(&["backup", foreign.to_str().unwrap(), "--force"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(fs::read_to_string(foreign.join("notes.txt")).unwrap(), "mine", "other files are left alone");
    let (rc, _, err) = v.run(&["backup", foreign.to_str().unwrap()]);
    assert_eq!(rc, 0, "a backup directory now: {err}");
}

#[test]
fn one_run_at_a_time_and_a_wrong_key_changes_nothing() {
    let mut v = Viber::new();
    v.backup(&[]);
    let before = snapshot(&v.backup_dir());
    let lock = fs::File::options().write(true).open(v.backup_dir().join(".viberdb-backup.lock")).unwrap();
    lock.lock().unwrap();
    v.writes(NEW_MESSAGE);
    let (rc, _, err) = v.run(&["backup", v.backup_dir().to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("another viberdb is working on the backup"), "{err}");
    drop(lock);
    assert_eq!(snapshot(&v.backup_dir()), before);

    let (rc, _, err) = v.run(&["--machine-id", "other", "backup", v.backup_dir().to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("no key opened"), "{err}");
    assert_eq!(snapshot(&v.backup_dir()), before);
}

#[test]
fn commands_that_need_the_profile_refuse_a_copy() {
    let v = Viber::new();
    v.backup(&[]);
    let dir = v.backup_dir();
    let dir = dir.to_str().unwrap();
    let plain = v.plain.to_str().unwrap();
    for args in [
        &["--backup", dir, "decrypt"][..],
        &["--backup", dir, "watch"],
        &["--backup", dir, "events"],
        &["--backup", dir, "backup", dir],
        &["--plain", plain, "backup", dir],
        &["--backup", dir, "--plain", plain, "chats"],
    ] {
        let (rc, out, err) = v.run(args);
        assert_eq!((rc, out.as_str()), (1, ""), "{args:?}");
        assert!(err.starts_with("viberdb: "), "{args:?}: {err}");
    }
    let (rc, _, err) = v.bare(&["--backup", v.dir.path().to_str().unwrap(), "chats"]);
    assert_eq!(rc, 1);
    assert!(err.contains("is not a viberdb backup"), "{err}");
}
