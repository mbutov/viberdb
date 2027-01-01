//! `viberdb backup DIR` and `--backup DIR` on a synthetic Viber profile (spec 002): the built binary, an
//! encrypted viber.db with its WAL, files of messages and avatars next to it.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use md5::{Digest, Md5};
use serde_json::Value;

#[allow(dead_code, reason = "only the key of a machine id")]
#[path = "../src/store/keys.rs"]
mod keys;
#[path = "support/sample.rs"]
mod sample;
#[path = "backup/sound.rs"]
mod sound;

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
        sample::write_live(
            &self.profile.join(PHONE),
            &self.enc_db,
            self.wal.as_ref().map(sample::WalWriter::bytes).as_deref(),
        );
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

    /// Viber writes its database anew (as after an update of Viber that changed the schema).
    fn replace(&mut self, history: &str) {
        fs::remove_file(&self.plain).unwrap();
        sample::plain_db(&self.plain, 4096, history);
        self.enc_db = sample::encrypt_db_with(&self.key, &fs::read(&self.plain).unwrap());
        self.wal = None;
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
        // the config of the test, never the one of the user (it may have a chat filter)
        let r = Command::new(BIN)
            .args(args)
            .env("XDG_CACHE_HOME", self.cache())
            .env("VIBERDB_CONFIG", self.dir.path().join("config.toml"))
            .output()
            .unwrap();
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
#[allow(clippy::cognitive_complexity, reason = "one scenario checked step by step")]
fn the_copy_reads_like_the_profile_without_it() {
    let v = Viber::new();
    let profile = snapshot(&v.profile);
    let rows = v.backup(&[]);
    assert_eq!(snapshot(&v.profile), profile, "the profile is not changed, nothing is created in it");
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

    // Viber writes all the time what no record shows (here the avatar of a chat): the copy stays (#191)
    v.writes("update ChatInfo set IconID = 'icon-2' where ChatID = 20");
    let rows = v.backup(&[]);
    assert_eq!((rows[0]["bytes"].as_i64(), rows[0]["new_messages"].as_i64()), (Some(0), Some(0)), "{rows:?}");
    assert_eq!(snapshot(&v.backup_dir()), before, "the history is not written again");

    v.writes(NEW_MESSAGE);
    let rows = v.backup(&[]);
    assert_eq!((rows[0]["messages"].as_i64(), rows[0]["new_messages"].as_i64()), (Some(5), Some(1)));
    assert!(v.history().ends_with("history-1.db"), "the history is updated in place (#288)");
    let left: Vec<String> = fs::read_dir(v.backup_dir().join(PHONE))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("history"))
        .collect();
    assert_eq!(left, ["history-1.db"], "no mark, no journal");
    assert_eq!(check(&v, false), (0, vec![]));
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
        &["--backup", dir, "events", "--after", "1.0.0", "--wait", "60"],
        &["--backup", dir, "backup", dir],
        &["--plain", plain, "backup", dir],
        &["--backup", dir, "--plain", plain, "chats"],
    ] {
        let (rc, out, err) = v.run(args);
        assert_eq!((rc, out.as_str()), (1, ""), "{args:?}");
        assert!(err.starts_with("viberdb: "), "{args:?}: {err}");
        if args.contains(&"watch") || args.contains(&"events") {
            assert!(err.contains("works with a Viber profile, not with a backup copy"), "{args:?}: {err}");
        }
    }
    let (rc, _, err) = v.bare(&["--backup", v.dir.path().to_str().unwrap(), "chats"]);
    assert_eq!(rc, 1);
    assert!(err.contains("is not a viberdb backup"), "{err}");
}

/// Files of messages next to the profile: a document and a photo with its thumbnail in the downloads, a
/// file never downloaded, a file still being downloaded; avatars of Alice and of the group.
fn with_files() -> Viber {
    let mut v = Viber::new();
    let downloads = v.profile.join("ViberDownloads");
    let account = v.profile.join(PHONE);
    for d in [&downloads, &account.join("Thumbnails"), &account.join("Avatars"), &account.join("Icons")] {
        fs::create_dir_all(d).unwrap();
    }
    fs::write(downloads.join("report.pdf"), "the report").unwrap();
    fs::write(downloads.join("photo.jpg"), "a photo").unwrap();
    fs::write(downloads.join("big.mp4"), "half").unwrap();
    fs::write(account.join("Thumbnails").join("thumb-1.jpg"), "small").unwrap();
    fs::write(account.join("Avatars").join("av-alice"), "alice").unwrap();
    fs::write(account.join("Icons").join("icon-family.jpg"), "family").unwrap();
    let file =
        |name: &str, size: usize| format!("{{\"fileInfo\": {{\"FileName\": \"{name}\", \"FileSize\": {size}}}}}");
    let at = |name: &str| downloads.join(name).to_str().unwrap().replace('\'', "''");
    v.writes(&format!(
        "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                            PayloadPath, ThumbnailPath) values
            (10, 1765000300000, 0, 10, 2, 2000, 11, '', '{}', '{}', ''),
            (11, 1765000360000, 0, 10, 2, 2001, 2, '', '{}', '{}', 'thumb-1.jpg'),
            (12, 1765000420000, 0, 10, 2, 2002, 11, '', '{}', '/nowhere/lost.doc', ''),
            (13, 1765000480000, 0, 10, 2, 2003, 3, '', '{}', '{}', '')",
        file("report.pdf", 10),
        at("report.pdf"),
        file("photo.jpg", 7),
        at("photo.jpg"),
        file("lost.doc", 3),
        file("big.mp4", 20),
        at("big.mp4"),
    ));
    v
}

/// A GET to the web interface at `host` with the session `cookie` (empty for none): the status and the body
/// (a streamed body stays in chunks: the tests look for a text in it).
fn web_get(host: &str, path: &str, cookie: &str) -> (u16, String, String) {
    web_get_with(host, path, cookie, "")
}

/// `web_get` with more header lines, each with its line end.
fn web_get_with(host: &str, path: &str, cookie: &str, more: &str) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(host).unwrap();
    let cookie = if cookie.is_empty() { String::new() } else { format!("Cookie: {cookie}\r\n") };
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n{cookie}{more}Connection: close\r\n\r\n").unwrap();
    let mut raw = String::new();
    s.read_to_string(&mut raw).unwrap();
    let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
    let status = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    (status, head.to_string(), body.to_string())
}

/// The web interface of a source (`args` before `web`) with an open session: the server (killed also when an
/// assert fails, else it is left running), its host and the cookie.
fn web_of(v: &Viber, args: &[&str]) -> (Killed, String, String) {
    use std::io::BufRead;
    let mut web = Killed(
        Command::new(BIN)
            .args(args)
            .args(["web", "--no-open"])
            .env("XDG_CACHE_HOME", v.cache())
            .env("VIBERDB_CONFIG", v.dir.path().join("config.toml"))
            .env("HOME", v.dir.path())
            .env("LOCALAPPDATA", v.dir.path())
            .env("VIBERDB_NO_UPDATE_CHECK", "1")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    std::io::BufReader::new(web.0.stderr.take().unwrap()).read_line(&mut line).unwrap();
    let link = line.split_whitespace().find(|w| w.starts_with("http://")).unwrap_or_else(|| panic!("{line}"));
    let (host, key) = link.trim_start_matches("http://").split_once("/?key=").unwrap();
    let (status, head, _) = web_get(host, &format!("/?key={key}"), "");
    assert_eq!(status, 303, "{head}");
    let cookie =
        head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().to_string();
    (web, host.to_string(), cookie)
}

#[test]
fn the_web_interface_shows_the_avatars_of_a_profile() {
    let v = with_files();
    let account = v.profile.join(PHONE);
    let profile = snapshot(&v.profile);
    let (_web, host, cookie) = web_of(&v, &["--profile", v.profile.to_str().unwrap()]);
    for (path, want) in [
        ("/avatar/contact/2", "alice"),
        ("/avatar/chat/20", "family"),
        // the direct chat has no picture of its own: the one of Alice
        ("/avatar/chat/10", "alice"),
    ] {
        let (status, head, body) = web_get(&host, path, &cookie);
        assert!(status == 200 && body.contains(want), "{path}: {status}: {body}");
        assert!(head.contains("Cache-Control: private, max-age=600"), "{path}: {head}");
    }
    // Bob and the community have no picture; the owner of the direct chat is not taken for the other person
    for path in ["/avatar/contact/1", "/avatar/contact/3", "/avatar/chat/30", "/avatar/chat/2", "/avatar/contact/99"] {
        assert_eq!(web_get(&host, path, &cookie).0, 404, "{path}");
    }
    assert_eq!(web_get(&host, "/avatar/chat/10", "").0, 403, "nothing without the session");
    // a file that went away is no avatar
    fs::remove_file(account.join("Avatars").join("av-alice")).unwrap();
    assert_eq!(web_get(&host, "/avatar/chat/10", &cookie).0, 404);
    fs::write(account.join("Avatars").join("av-alice"), "alice").unwrap();
    let names = |s: &BTreeMap<PathBuf, _>| s.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&snapshot(&v.profile)), names(&profile), "nothing is created in the profile");
}

#[test]
fn the_web_interface_shows_the_avatars_the_copy_kept() {
    let v = with_files();
    v.backup(&[]);
    fs::write(v.profile.join(PHONE).join("Avatars").join("av-alice"), "alice, newer").unwrap();
    v.backup(&[]);
    let dir = v.backup_dir();
    let (_web, host, cookie) = web_of(&v, &["--backup", dir.to_str().unwrap()]);
    let host = host.as_str();
    let (status, _, body) = web_get(host, "/api/avatars/contact/2", &cookie);
    let list: Value = serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"));
    let kept = list["avatars"].as_array().unwrap();
    // the newest one is the avatar now, shown without n
    assert_eq!((status, kept.len()), (200, 1), "{body}");
    assert_eq!(kept[0]["n"].as_i64(), Some(1));
    assert!(kept.iter().all(|a| a["added"].as_str().is_some_and(|t| t.len() >= 10)), "{body}");
    let (status, _, body) = web_get(host, "/avatar/contact/2?n=1", &cookie);
    assert!(status == 200 && body.contains("alice"), "{status}: {body}");
    let (status, _, body) = web_get(host, "/avatar/contact/2?n=2", &cookie);
    assert!(status == 200 && body.contains("alice, newer"), "{status}: {body}");
    let (status, head, body) = web_get(host, "/avatar/contact/2", &cookie);
    assert!(head.contains("Cache-Control: private, max-age=600") && head.contains("Vary: Cookie"), "{head}");
    assert!(!head.contains("no-store"), "{head}");
    let (_, refused, _) = web_get(host, "/avatar/contact/2", "");
    assert!(refused.contains("Cache-Control: no-store"), "a refusal is not kept: {refused}");
    assert!(status == 200 && body.contains("alice, newer"), "the newest without n: {status}: {body}");
    for path in ["/avatar/contact/2?n=3", "/avatar/contact/2?n=0", "/avatar/contact/2?n=x", "/api/avatars/file/2"] {
        assert_eq!(web_get(host, path, &cookie).0, 404, "{path}");
    }
    let (status, _, body) = web_get(host, "/api/avatars/contact/3", &cookie);
    assert_eq!((status, body.as_str()), (200, r#"{"avatars":[]}"#));
    files_of_messages_are_served(host, &cookie);
    a_part_of_a_file_is_served(host, &cookie);
    assert_eq!(web_get(host, "/api/avatars/contact/2", "").0, 403, "nothing without the session");
}

/// Viber often has no file of an avatar any more: the last one the copy of the config kept is shown, and named so.
#[test]
fn the_last_avatar_kept_stands_for_one_viber_has_no_more() {
    let v = with_files();
    let alice = v.profile.join(PHONE).join("Avatars").join("av-alice");
    v.backup(&[]);
    fs::write(&alice, "alice, newer").unwrap();
    v.backup(&[]);
    let dir = v.backup_dir();
    fs::write(v.dir.path().join("config.toml"), format!("[backup]\ndir = {:?}\n", dir.to_str().unwrap())).unwrap();
    let (_web, host, cookie) = web_of(&v, &["--profile", v.profile.to_str().unwrap()]);
    let list = || -> Value {
        let (status, _, body) = web_get(&host, "/api/avatars/contact/2", &cookie);
        assert_eq!(status, 200, "{body}");
        serde_json::from_str(&body).unwrap()
    };
    let earlier =
        |l: &Value| l["avatars"].as_array().unwrap().iter().map(|a| a["n"].as_i64().unwrap()).collect::<Vec<_>>();
    let now = list();
    assert_eq!((earlier(&now), now.get("saved")), (vec![1], None), "the profile has it");
    fs::remove_file(&alice).unwrap();
    for path in ["/avatar/contact/2", "/avatar/chat/10"] {
        let (status, _, body) = web_get(&host, path, &cookie);
        assert!(status == 200 && body.contains("alice, newer"), "{path}: {status}: {body}");
    }
    let saved = list();
    assert_eq!(earlier(&saved), [1], "the one shown is not repeated");
    assert!(saved["saved"].as_str().is_some_and(|t| t.len() >= 10), "{saved}");
    assert_eq!(web_get(&host, "/avatar/contact/3", &cookie).0, 404, "never had one");
}

/// The same picture downloaded again (another time of its file) is not kept twice, and the copy of the avatar the
/// profile has now is no earlier one.
#[test]
fn a_picture_downloaded_again_is_one_avatar() {
    let v = with_files();
    v.backup(&[]);
    let alice = v.profile.join(PHONE).join("Avatars").join("av-alice");
    let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    fs::File::options().write(true).open(&alice).unwrap().set_modified(hour_ago).unwrap();
    v.backup(&[]);
    let avatars = v.backup_dir().join(PHONE).join("avatars");
    let kept = || {
        fs::read_dir(&avatars)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("contact-2-"))
            .count()
    };
    assert_eq!(kept(), 1);
    // another picture of the same size is a new one
    fs::write(&alice, "ALICE").unwrap();
    v.backup(&[]);
    assert_eq!(kept(), 2);
}

/// A child process killed when it goes out of scope.
struct Killed(std::process::Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The files of messages the copy kept, named by chat, time and token.
fn files_of_messages_are_served(host: &str, cookie: &str) {
    for (query, want) in [
        ("ts=1765000300000&token=2000", Some("the report")),
        ("ts=1765000360000&token=2001", Some("a photo")),
        ("ts=1765000360000&token=2001&thumb=1", Some("small")),
        ("ts=1765000420000&token=2002", None),
        ("ts=1765000300001&token=2000", None),
        ("ts=1765000300000&token=2001", None),
    ] {
        let (status, _, body) = web_get(host, &format!("/file?chat=10&{query}"), cookie);
        match want {
            Some(text) => assert!(status == 200 && body.contains(text), "{query}: {status}: {body}"),
            None => assert_eq!(status, 404, "{query}: {body}"),
        }
    }
}

/// A player asks for parts of a file: it seeks by them, and finds the index of a video at its end.
fn a_part_of_a_file_is_served(host: &str, cookie: &str) {
    let ask = |range: &str| web_get_with(host, "/file?chat=10&ts=1765000360000&token=2001", cookie, range);
    let (status, head, whole) = ask("");
    let size = whole.len();
    assert!(status == 200 && head.contains("Accept-Ranges: bytes"), "{head}");
    assert!(head.contains(&format!("Content-Length: {size}")), "{head}");
    let (status, head, body) = ask("Range: bytes=2-4\r\n");
    assert_eq!((status, body.as_str()), (206, &whole[2..5]), "{head}");
    assert!(head.contains(&format!("Content-Range: bytes 2-4/{size}")), "{head}");
    assert_eq!(ask("Range: bytes=-3\r\n").2, whole[size - 3..]);
    let (status, head, _) = ask(&format!("Range: bytes={size}-\r\n"));
    assert!(status == 416 && head.contains(&format!("Content-Range: bytes */{size}")), "{head}");
}

fn manifest_files(v: &Viber) -> Vec<(String, String, String)> {
    let m = v.manifest();
    m["accounts"][0]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            let s = |k: &str| f[k].as_str().unwrap().to_string();
            (s("kind"), s("key"), s("path"))
        })
        .collect()
}

#[test]
#[allow(clippy::cognitive_complexity, reason = "one scenario checked step by step")]
fn files_of_messages_and_avatars_are_copied_once() {
    let v = with_files();
    let r = &v.backup(&[])[0];
    assert_eq!((r["files"].as_i64(), r["missing_files"].as_i64()), (Some(5), Some(2)), "{r}");
    let files = manifest_files(&v);
    let kinds: Vec<(&str, &str)> = files.iter().map(|(k, key, _)| (k.as_str(), key.as_str())).collect();
    assert_eq!(
        kinds,
        [("file", "2000"), ("file", "2001"), ("thumbnail", "2001"), ("avatar", "contact-2"), ("avatar", "chat-20")]
    );
    let report = v.backup_dir().join(&files[0].2);
    assert_eq!(fs::read_to_string(&report).unwrap(), "the report");
    assert!(files[0].2.starts_with(&format!("{PHONE}/files/2025-12/20251206-")), "{}", files[0].2);
    assert!(files[0].2.ends_with("_2000.pdf") && files[2].2.ends_with("_2001_thumb.jpg"), "{files:?}");
    assert!(files.iter().all(|f| !f.2.contains("report") && !f.2.contains("Alice")), "no names from the chat");
    let m = v.manifest();
    let entry = &m["accounts"][0]["files"][0];
    assert_eq!(
        (entry["name"].as_str(), entry["size"].as_i64(), entry["token"].as_i64()),
        (Some("report.pdf"), Some(10), Some(2000))
    );

    // nothing new: nothing is read or written
    let before = snapshot(&v.backup_dir());
    let r = &v.backup(&[])[0];
    assert_eq!((r["files"].as_i64(), r["missing_files"].as_i64(), r["bytes"].as_i64()), (Some(0), Some(2), Some(0)));
    assert_eq!(snapshot(&v.backup_dir()), before);

    // the download finished; the report is gone from the machine; Alice has a new picture
    let downloads = v.profile.join("ViberDownloads");
    fs::write(downloads.join("big.mp4"), "twenty bytes video!!").unwrap();
    fs::remove_file(downloads.join("report.pdf")).unwrap();
    fs::write(v.profile.join(PHONE).join("Avatars").join("av-alice"), "alice, newer").unwrap();
    let r = &v.backup(&[])[0];
    assert_eq!((r["files"].as_i64(), r["missing_files"].as_i64()), (Some(2), Some(1)), "{r}");
    assert_eq!(fs::read_to_string(&report).unwrap(), "the report", "a file once copied stays");
    let files = manifest_files(&v);
    let alice: Vec<&str> = files.iter().filter(|f| f.1 == "contact-2").map(|f| f.2.as_str()).collect();
    assert_eq!(
        alice,
        [format!("{PHONE}/avatars/contact-2-1"), format!("{PHONE}/avatars/contact-2-2")].map(|p| p + ".jpg")
    );

    // the copy gives its own files
    let found = v.on_copy(&["--format", "json", "attachments", "Alice"]);
    let status: Vec<(&str, &str)> =
        found.iter().map(|f| (f["status"].as_str().unwrap(), f["file_name"].as_str().unwrap())).collect();
    assert_eq!(status, [("file", "report.pdf"), ("file", "photo.jpg"), ("missing", "lost.doc"), ("file", "big.mp4")]);
    assert!(found[0]["path"].as_str().unwrap().starts_with(v.backup_dir().to_str().unwrap()));
    let out = v.dir.path().join("out");
    let dir = v.backup_dir();
    let (rc, _, err) =
        v.bare(&["--backup", dir.to_str().unwrap(), "attachments", "Alice", "--copy-to", out.to_str().unwrap()]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(snapshot(&out).len(), 3);
    let local: Vec<String> = v
        .on_copy(&["--format", "json", "messages", "Alice", "--files"])
        .iter()
        .filter_map(|m| m["local_path"].as_str().map(str::to_string))
        .collect();
    assert!(local.iter().filter(|p| !p.is_empty()).all(|p| p.starts_with(dir.to_str().unwrap())), "{local:?}");
}

#[test]
fn no_files_copies_only_the_history() {
    let v = with_files();
    let r = &v.backup(&["--no-files"])[0];
    assert_eq!((r["files"].as_i64(), r["missing_files"].as_i64()), (Some(0), Some(0)));
    assert!(!v.backup_dir().join(PHONE).join("files").exists());
    assert!(manifest_files(&v).is_empty());
}

/// `backup --check [--repair]`: the exit code and the lines of stderr.
fn check(v: &Viber, repair: bool) -> (i32, Vec<String>) {
    let dir = v.backup_dir();
    let mut args = vec!["--format", "json", "backup", "--check", dir.to_str().unwrap()];
    if repair {
        args.push("--repair");
    }
    let (rc, out, err) = v.bare(&args);
    let accounts = v.manifest()["accounts"].as_array().unwrap().len();
    assert_eq!(out.lines().count(), accounts, "a record per account: {out}");
    (rc, err.lines().map(str::to_string).collect())
}

#[test]
fn check_finds_damage_and_repair_mends_what_it_can() {
    let v = with_files();
    v.backup(&[]);
    assert_eq!(check(&v, false), (0, vec![]));
    let files = manifest_files(&v);
    let (report, photo) = (v.backup_dir().join(&files[0].2), v.backup_dir().join(&files[1].2));
    fs::write(&photo, "A PHOTO").unwrap(); // the same size, other bytes
    fs::remove_file(&report).unwrap();
    let (rc, err) = check(&v, false);
    assert_eq!(rc, 1);
    assert_eq!(err, [format!("{}: missing", files[0].2), format!("{}: md5 differs from the manifest", files[1].2)]);

    // an interrupted run left a history and a file that are not in the manifest
    let extra_history = v.backup_dir().join(PHONE).join("history-9.db");
    fs::write(&extra_history, "half").unwrap();
    let extra_file = v.backup_dir().join(PHONE).join("files").join("2026-01").join("x.jpg");
    fs::create_dir_all(extra_file.parent().unwrap()).unwrap();
    fs::write(&extra_file, "x").unwrap();
    fs::write(v.backup_dir().join(".viberdb-abc.part"), "manifest in the making").unwrap();
    let (rc, err) = check(&v, false);
    assert_eq!((rc, err.len()), (1, 5), "{err:?}");
    assert!(err.iter().any(|l| l == &format!("{PHONE}/history-9.db: extra (not in the manifest)")), "{err:?}");

    // the files are still on the machine: copied again; the extra ones go
    let (rc, err) = check(&v, true);
    assert_eq!(rc, 0, "{err:?}");
    assert_eq!(err.len(), 5, "{err:?}");
    assert_eq!(fs::read_to_string(&photo).unwrap(), "a photo");
    assert!(report.exists() && !extra_history.exists() && !extra_file.exists());
    assert_eq!(check(&v, false), (0, vec![]));

    // gone from the copy and from the machine: stays a problem; a damaged history too
    fs::remove_file(&report).unwrap();
    fs::remove_file(v.profile.join("ViberDownloads").join("report.pdf")).unwrap();
    fs::write(v.history(), "not a database any more").unwrap();
    let (rc, err) = check(&v, true);
    assert_eq!(rc, 1);
    assert_eq!(err.len(), 2, "{err:?}");
    assert!(err[0].starts_with(&format!("{PHONE}/history-1.db: ")), "{err:?}");
}

#[test]
fn an_interrupted_run_leaves_the_previous_copy() {
    let mut v = Viber::new();
    v.backup(&[]);
    let manifest = fs::read(v.backup_dir().join("viberdb-backup.json")).unwrap();
    let history = fs::read(v.history()).unwrap();
    // what a run killed before its commit leaves: the next generation and a file, both not in the manifest
    fs::write(v.backup_dir().join(PHONE).join("history-2.db"), "half a history").unwrap();
    fs::write(v.backup_dir().join(PHONE).join(".history-2.db.part"), "half a history").unwrap();
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 3, "the previous copy reads");
    assert_eq!(fs::read(v.backup_dir().join("viberdb-backup.json")).unwrap(), manifest);
    assert_eq!(fs::read(v.history()).unwrap(), history);
    // the next run overwrites them and commits
    v.writes(NEW_MESSAGE);
    v.backup(&[]);
    assert!(v.history().ends_with("history-1.db"), "updated in place; what the killed run left is gone");
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 4);
    assert_eq!(check(&v, false), (0, vec![]));
}

/// The state a kill in the middle of an update in place leaves: the mark, half the pages written, and the
/// journal of SQLite that takes them back.
fn killed_in_place(v: &Viber) {
    let history = v.history();
    let journal = history.with_file_name("history-1.db-journal");
    let con = rusqlite::Connection::open(&history).unwrap();
    // a cache of one page: the pages go to the file before the commit
    con.execute_batch(
        "pragma cache_size = 1; begin; update Events set Body = 'half written';
         with recursive n(i) as (select 100 union all select i + 1 from n where i < 3000)
         insert into Contact(ContactID, Name) select i, 'half written' from n;",
    )
    .unwrap();
    let (half, undo) = (fs::read(&history).unwrap(), fs::read(&journal).unwrap());
    con.execute_batch("rollback").unwrap();
    drop(con);
    assert!(String::from_utf8_lossy(&half).contains("half written"));
    fs::write(&history, half).unwrap();
    fs::write(&journal, undo).unwrap();
    fs::write(history.with_file_name(".history-update"), "history-1.db").unwrap();
}

#[test]
fn a_kill_in_the_middle_of_an_update_in_place_keeps_the_history() {
    let mut v = Viber::new();
    v.backup(&[]);
    let whole = fs::read(v.history()).unwrap();
    // a reader takes the half written pages back
    killed_in_place(&v);
    assert_eq!(texts(&v.on_copy(&["--format", "json", "messages", "Alice"])), ["Привет", "hi", "ПРИВЕТ всем"]);
    assert_eq!(fs::read(v.history()).unwrap(), whole);
    // --check says what happened, --repair records it
    killed_in_place(&v);
    let (rc, err) = check(&v, false);
    assert_eq!((rc, err.len()), (1, 1), "{err:?}");
    assert!(err[0].contains("an update was interrupted"), "{err:?}");
    assert_eq!(check(&v, true).0, 0);
    assert_eq!(check(&v, false), (0, vec![]));
    // the next run goes on, also when Viber wrote nothing since
    killed_in_place(&v);
    v.backup(&[]);
    assert_eq!(check(&v, false), (0, vec![]));
    killed_in_place(&v);
    v.writes(NEW_MESSAGE);
    v.backup(&[]);
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 4);
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn a_kill_between_the_history_and_the_manifest_is_recorded_by_the_next_run() {
    let mut v = Viber::new();
    v.backup(&[]);
    let manifest = fs::read(v.backup_dir().join("viberdb-backup.json")).unwrap();
    v.writes(NEW_MESSAGE);
    v.backup(&[]);
    // the history is the new one, the manifest still the previous
    fs::write(v.backup_dir().join("viberdb-backup.json"), manifest).unwrap();
    fs::write(v.history().with_file_name(".history-update"), "history-1.db").unwrap();
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 4);
    assert_eq!(check(&v, false).0, 1);
    let r = &v.backup(&[])[0];
    assert_eq!((r["messages"].as_i64(), r["new_messages"].as_i64()), (Some(5), Some(0)), "{r}");
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn a_new_history_is_written_when_the_one_of_the_copy_cannot_be_updated() {
    let mut v = Viber::new();
    v.backup(&[]);
    // a reader in the middle of a query: the update does not wait for it for ever
    let reader = rusqlite::Connection::open(v.history()).unwrap();
    reader.execute_batch("begin; select count(*) from Events").unwrap();
    v.writes(NEW_MESSAGE);
    v.backup(&[]);
    assert!(v.history().ends_with("history-2.db"));
    drop(reader);
    // other bytes than the manifest says: they do not get a new md5
    let con = rusqlite::Connection::open(v.history()).unwrap();
    con.execute_batch("update Settings set Value = 'x'").unwrap();
    drop(con);
    v.writes("update Events set Body = 'edited' where Token = 1001");
    let (rc, _, err) = v.run(&["backup", v.backup_dir().to_str().unwrap()]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("was changed by another program"), "{err}");
    assert!(v.history().ends_with("history-3.db"));
    assert_eq!(texts(&v.on_copy(&["--format", "json", "messages", "Alice"]))[1], "edited");
}

#[test]
fn what_no_record_shows_writes_nothing() {
    let mut v = Viber::with_history(&format!(
        "{HISTORY}
         update Events set Info = '{{\"desktop_info\":{{\"comments_count\":1,\"last_comment_num\":1}},\"a\":1}}'
          where Token = 1003;"
    ));
    v.backup(&[]);
    let mut bytes = |sql: &str| {
        v.writes(sql);
        v.backup(&[])[0]["bytes"].as_i64().unwrap()
    };
    // #288: a contact nothing names, and the counters of the comments under a post
    assert_eq!(bytes("insert into Contact values (90, '', 'Someone', null, 'mid-90', null)"), 0);
    assert_eq!(bytes("delete from Contact where ContactID = 90"), 0);
    let info = "json_set(Info, '$.desktop_info.comments_count', 2, '$.desktop_info.last_comment_token', 5)";
    assert_eq!(bytes(&format!("update Events set Info = {info} where Token = 1003")), 0);
    // the rest of Info, a contact of the address book, a member
    assert!(bytes("update Events set Info = json_set(Info, '$.a', 2) where Token = 1003") > 0);
    assert!(bytes("insert into Contact values (91, 'Dan', '', null, 'mid-91', null)") > 0);
    assert_eq!(bytes("insert into Contact values (92, '', 'Eve', null, 'mid-92', null)"), 0);
    assert!(bytes("insert into ChatRelation values (20, 92, 1)") > 0);
}

#[test]
fn messages_deleted_in_viber_stay_in_the_copy() {
    let mut v = Viber::new();
    v.backup(&[]);
    // "hi" deleted for me (the row is gone), "Привет" deleted for everyone (code 72, no text)
    v.writes(
        "delete from Events where Token = 1001; update Events set MessageType = 72, Body = null where Token = 1000;",
    );
    assert_eq!(texts(&v.live(&["--format", "json", "messages", "Alice"])), ["", "ПРИВЕТ всем"]);
    let r = &v.backup(&[])[0];
    assert_eq!((r["messages"].as_i64(), r["deleted"].as_i64()), (Some(4), Some(2)), "{r}");
    let copy = v.on_copy(&["--format", "json", "messages", "Alice"]);
    let got: Vec<(&str, &str, &str)> = copy
        .iter()
        .map(|m| {
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("-");
            (s("text"), s("type"), s("deleted_for"))
        })
        .collect();
    assert_eq!(got, [("Привет", "text", "everyone"), ("hi", "text", "me"), ("ПРИВЕТ всем", "text", "-")]);
    assert_eq!(copy[0]["deleted_in_viber"].as_str().map(str::len), Some(19), "a local time");
    assert!(copy[2].get("deleted_in_viber").is_none(), "no fields without a mark");
    let found = v.on_copy(&["--format", "json", "search", "привет"]);
    assert_eq!(found.len(), 2, "a deleted message is found in the copy");
    // --deleted: the marked ones, with a text and other filters too (spec 005 FR-023)
    assert_eq!(texts(&v.on_copy(&["--format", "json", "search", "--deleted"])), ["hi", "Привет"]);
    assert_eq!(texts(&v.on_copy(&["--format", "json", "search", "hi", "--deleted"])), ["hi"]);
    assert_eq!(texts(&v.on_copy(&["--format", "json", "messages", "Alice", "--deleted"])), ["Привет", "hi"]);
    assert_eq!(texts(&v.live(&["--format", "json", "messages", "Alice", "--deleted"])), [""], "type deleted");
    // the marks stay as they are on the next runs
    v.writes(NEW_MESSAGE);
    let r = &v.backup(&[])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["deleted"].as_i64(), r["new_messages"].as_i64()),
        (Some(5), Some(2), Some(1))
    );
}

const OTHER: &str = "375000000009";

#[test]
fn every_account_has_its_history_and_one_that_left_stays() {
    let v = Viber::new();
    let config = rusqlite::Connection::open(v.profile.join("config.db")).unwrap();
    config.execute(&format!("insert into Accounts values ('{OTHER}', 'Work', {TIMESTAMP}, 0)"), []).unwrap();
    sample::write_live(&v.profile.join(OTHER), &v.enc_db, None);
    let rows = v.backup(&[]);
    let accounts: Vec<&str> = rows.iter().map(|r| r["account"].as_str().unwrap()).collect();
    assert_eq!(accounts, [PHONE, OTHER]);
    let other = v.on_copy(&["--account", OTHER, "--format", "json", "chats"]);
    assert_eq!(other.len(), 2);
    let (rc, _, err) = v.bare(&["--backup", v.backup_dir().to_str().unwrap(), "--account", "1", "chats"]);
    assert_eq!(rc, 1);
    assert!(err.contains("not in the backup"), "{err}");

    // the owner left the second account: its history stays as it was, without marks
    config.execute(&format!("delete from Accounts where ID = '{OTHER}'"), []).unwrap();
    drop(config);
    fs::remove_dir_all(v.profile.join(OTHER)).unwrap();
    let rows = v.backup(&[]);
    assert_eq!(rows.len(), 1);
    let m = v.manifest();
    let left = m["accounts"].as_array().unwrap().iter().find(|a| a["id"] == OTHER).unwrap();
    assert_eq!((left["in_profile"].as_bool(), left["deleted"].as_i64()), (Some(false), Some(0)));
    assert_eq!(v.on_copy(&["--account", OTHER, "--format", "json", "chats"]), other);
    assert_eq!(check(&v, false), (0, vec![]));
}

/// The history of HISTORY in the schema of Viber 27.x (69): Events with Messages.
const HISTORY_69: &str = "
    create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT,
                         DownloadID TEXT);
    create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER,
                          IconID TEXT);
    create table ChatRelation(ChatID INTEGER, ContactID INTEGER, PGRole INTEGER);
    create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER, Direction INTEGER, Type INTEGER,
                        ChatID INTEGER, ContactID INTEGER, Token INTEGER);
    create table Messages(EventID INTEGER PRIMARY KEY, Type INTEGER, Body TEXT, Info TEXT, PayloadPath TEXT,
                          ThumbnailPath TEXT, StickerID INTEGER);
    create table Versions(VersionNumber TEXT, TimeStamp INT);
    create table Settings(Title TEXT, Value TEXT);
    insert into Versions values ('69.0.0.0', 1);
    insert into Settings values ('ViberVersion', '27.3.0.2');
    insert into Contact values (1, 'Me', '', '+375000000001', 'mid-me', null),
                               (2, 'Alice', '', '+375000000002', 'mid-alice', 'av-alice'),
                               (3, 'Bob', '', '+375000000003', 'mid-bob', null);
    insert into ChatInfo values (10, '', null, 0, 255, null), (20, 'Family', 7001, 4, 255, 'icon-family'),
                                (30, 'News', 7002, 4, 3, null);
    insert into ChatRelation values (10, 1, 1), (10, 2, 1), (20, 1, 2), (20, 2, 1), (20, 3, 1), (30, 1, 1);
    insert into Events values (1, 1765000000000, 0, 0, 10, 2, 1000), (2, 1765000060000, 0, 0, 10, 2, 1001),
                              (3, 1765000120000, 1, 0, 10, 1, 1002), (4, 1765000180000, 0, 0, 20, 3, 1003),
                              (5, 1765000100000, 0, 0, 10, 2, 999);
    insert into Messages values (1, 1, 'Привет', null, '', '', null), (2, 1, 'hi', null, '', '', null),
                                (3, 1, 'ПРИВЕТ всем', null, '', '', null), (4, 1, 'family news', null, '', '', null),
                                (5, 4, null, null, '', '', 42);";

#[test]
fn an_update_of_viber_translates_the_copy_and_keeps_the_old_one() {
    let mut v = Viber::with_history(HISTORY_69);
    let r = &v.backup(&[])[0];
    assert_eq!(r["messages"].as_i64(), Some(5));
    let old = fs::read(v.history()).unwrap();
    // Viber 29.7 translated its database (the sticker, sent before, is gone from it) and got a message
    v.replace(&format!("{HISTORY}\n{NEW_MESSAGE}"));
    let r = &v.backup(&[])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["deleted"].as_i64(), r["new_messages"].as_i64()),
        (Some(6), Some(1), Some(1)),
        "{r}"
    );
    let m = v.manifest();
    let acc = &m["accounts"][0];
    assert_eq!((acc["schema_version"].as_i64(), acc["profile_schema_version"].as_i64()), (Some(83), Some(83)));
    let change = &acc["schema_changes"][0];
    assert_eq!((change["from"].as_i64(), change["to"].as_i64()), (Some(69), Some(83)), "{change}");
    let previous = v.backup_dir().join(change["previous"].as_str().unwrap());
    assert_eq!(fs::read(&previous).unwrap(), old, "the history before the change, as it was");
    let alice = v.on_copy(&["--format", "json", "messages", "Alice"]);
    let got: Vec<(&str, &str)> = alice
        .iter()
        .map(|m| (m["type"].as_str().unwrap(), m.get("deleted_for").and_then(Value::as_str).unwrap_or("-")))
        .collect();
    assert_eq!(got, [("text", "-"), ("text", "-"), ("sticker", "me"), ("text", "-"), ("text", "-")]);
    let con = rusqlite::Connection::open(v.history()).unwrap();
    let origin: (String, i64, i64) = con
        .query_row("select e.Body, o.Schema, o.EventID from ViberdbOrigin o join Events e using (EventID)", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .unwrap();
    assert_eq!(origin, ("42".into(), 69, -1), "the sticker came from schema 69; its id 5 is taken by the new message");
    drop(con);
    let (rc, out, err) = v.bare(&["--backup", v.backup_dir().to_str().unwrap(), "--format", "json", "info"]);
    assert_eq!(rc, 0, "{err}");
    let info: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(info["accounts"][0]["schema_changes"][0]["from"].as_i64(), Some(69), "{info}");
    assert_eq!(check(&v, false), (0, vec![]));
}

/// Whether the messages of a chat of the copy are found without reading the whole history.
fn finds_chats_by_an_index(v: &Viber) -> bool {
    let con = rusqlite::Connection::open(v.history()).unwrap();
    let plan: String =
        con.query_row("explain query plan select * from Events where ChatID = 1", [], |r| r.get(3)).unwrap();
    plan.starts_with("SEARCH")
}

/// The copy as 0.14.3 left it after a translation: no indexes of the messages, the rules of building 1.
fn drop_indexes(v: &Viber) {
    let path = v.history();
    let con = rusqlite::Connection::open(&path).unwrap();
    con.execute_batch("drop index Events_Token_Index; drop index Events_ChatID_SortOrder_TimeStamp_Index").unwrap();
    drop(con);
    let history = fs::read(&path).unwrap();
    let mut m = v.manifest();
    let acc = &mut m["accounts"][0];
    acc["history_format"] = 1.into();
    acc["history_size"] = history.len().into();
    acc["history_md5"] = Md5::digest(&history).iter().map(|b| format!("{b:02x}")).collect::<String>().into();
    fs::write(v.backup_dir().join("viberdb-backup.json"), m.to_string()).unwrap();
}

#[test]
fn a_source_of_a_newer_schema_takes_the_copy_up() {
    // 004 edge cases, 002 FR-026: the copy is in 69 (Viber 27.3 here), the other machine has 29.7 (83) and
    // a message this one lacks; the copy goes up to 83, the old history is kept aside (FR-025)
    let v = Viber::with_history(HISTORY_69);
    assert_eq!(v.backup(&[])[0]["messages"].as_i64(), Some(5));
    let old = fs::read(v.history()).unwrap();
    let laptop = Viber::with_history(&format!("{HISTORY}\n{NEW_MESSAGE}"));
    laptop.backup(&[]);
    let r = &v.backup(&["--add", laptop.backup_dir().to_str().unwrap()])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["added_messages"].as_i64(), r["deleted"].as_i64()),
        (Some(6), Some(1), Some(0)),
        "{r}"
    );
    let acc = &v.manifest()["accounts"][0];
    assert_eq!((acc["schema_version"].as_i64(), acc["profile_schema_version"].as_i64()), (Some(83), Some(69)), "{acc}");
    let change = &acc["schema_changes"][0];
    assert_eq!((change["from"].as_i64(), change["to"].as_i64()), (Some(69), Some(83)), "{change}");
    assert_eq!(fs::read(v.backup_dir().join(change["previous"].as_str().unwrap())).unwrap(), old);
    let alice = v.on_copy(&["--format", "json", "messages", "Alice"]);
    assert!(
        alice.iter().any(|m| m["type"] == "sticker" && m.get("deleted_for").is_none()),
        "the sticker stays: {alice:?}"
    );
    assert_eq!(check(&v, false), (0, vec![]));
    assert!(finds_chats_by_an_index(&v), "after the translation of the copy");
    // a copy 0.14.3 translated has no indexes: the next update gives them, though nothing changed in Viber
    drop_indexes(&v);
    assert!(!finds_chats_by_an_index(&v));
    // the profile of 27.3 again: it is translated up to the copy, nothing is lost or marked
    let r = &v.backup(&["--refresh"])[0];
    assert_eq!((r["messages"].as_i64(), r["deleted"].as_i64()), (Some(6), Some(0)), "{r}");
    assert!(finds_chats_by_an_index(&v), "after the translation of the profile");
    assert_eq!(v.manifest()["accounts"][0]["schema_version"].as_i64(), Some(83));
    assert_eq!(check(&v, false), (0, vec![]));
}

/// HISTORY_69 as Viber 13.9 keeps it (spec 016): the string schema in a Versions of five columns.
fn history_13_9() -> String {
    HISTORY_69
        .replace(
            "create table Versions(VersionNumber TEXT, TimeStamp INT);",
            "create table Versions(VersionID INTEGER PRIMARY KEY AUTOINCREMENT, VersionNumber VARCHAR(20),
                                   TimeStamp LONGINT NOT NULL, Status SMALLINT NOT NULL, Title VARCHAR(200));",
        )
        .replace(
            "insert into Versions values ('69.0.0.0', 1);",
            "insert into Versions values (1, '13.9.0.2', 1, 3, 'v');",
        )
        .replace("'27.3.0.2'", "'13.9.1.10'")
}

/// The same profile after Viber 21.6 (schema 40) with one more message, the one HISTORY gets as NEW_MESSAGE.
fn history_40() -> String {
    format!(
        "{}
         insert into Events values (6, 1765000240000, 0, 0, 10, 2, 1004);
         insert into Messages values (6, 1, 'новое', null, '', '', null);",
        HISTORY_69
            .replace(
                "insert into Versions values ('69.0.0.0', 1);",
                "insert into Versions values ('13.9.0.2', 1), ('18.0.0.0', 2), ('40.0.0.0', 3);"
            )
            .replace("'27.3.0.2'", "'21.6.0.2'")
    )
}

#[test]
fn a_copy_started_on_viber_13_9_follows_the_updates_to_29() {
    let mut v = Viber::with_history(&history_13_9());
    let r = &v.backup(&[])[0];
    assert_eq!(r["messages"].as_i64(), Some(5), "{r}");
    assert_eq!(v.manifest()["accounts"][0]["schema_version"].as_i64(), Some(13), "13.9.0.2 ranks as 13");
    // Viber 21.6 went through the steps up to 40 (Versions in two columns) and got a message
    v.replace(&history_40());
    let r = &v.backup(&[])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["new_messages"].as_i64(), r["deleted"].as_i64()),
        (Some(6), Some(1), Some(0))
    );
    // Viber 29.7 translated it to 83 and dropped the sticker
    v.replace(&format!("{HISTORY}\n{NEW_MESSAGE}"));
    let r = &v.backup(&[])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["new_messages"].as_i64(), r["deleted"].as_i64()),
        (Some(6), Some(0), Some(1)),
        "{r}"
    );
    let acc = &v.manifest()["accounts"][0];
    assert_eq!(acc["schema_version"].as_i64(), Some(83));
    let changes: Vec<(i64, i64)> = acc["schema_changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["from"].as_i64().unwrap(), c["to"].as_i64().unwrap()))
        .collect();
    assert_eq!(changes.last(), Some(&(40, 83)), "{changes:?}");
    let kinds: Vec<String> = v
        .on_copy(&["--format", "json", "messages", "Alice"])
        .iter()
        .map(|m| {
            format!("{}:{}", m["type"].as_str().unwrap(), m.get("deleted_for").and_then(Value::as_str).unwrap_or("-"))
        })
        .collect();
    assert_eq!(kinds, ["text:-", "text:-", "sticker:me", "text:-", "text:-"]);
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn a_schema_newer_than_viberdb_knows_is_kept_aside() {
    let mut v = Viber::new();
    v.backup(&[]);
    let history = fs::read(v.history()).unwrap();
    v.replace(&HISTORY.replace("'83.0.0.0'", "'90.0.0.0'"));
    let dir = v.backup_dir();
    for round in 0..2 {
        let (rc, out, err) = v.run(&["--format", "json", "backup", dir.to_str().unwrap()]);
        assert_eq!(rc, 1, "{out}");
        assert!(err.contains("schema 90") && err.contains("viberdb upgrade"), "{err}");
        let m = v.manifest();
        let kept = m["accounts"][0]["unsupported"].as_array().unwrap();
        assert_eq!(kept.len(), 1, "round {round}: saved once");
        assert!(v.backup_dir().join(kept[0]["path"].as_str().unwrap()).is_file());
    }
    assert_eq!(fs::read(v.history()).unwrap(), history, "the history of the copy is not changed");
    assert_eq!(check(&v, false), (0, vec![]));
}

/// A copy made with Viber 27.x: the tables with the foreign keys Viber declares (it runs without them),
/// a photo with its transfer, a like, a call.
const COPY_69_FK: &str = "
    create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT UNIQUE, MID TEXT UNIQUE,
                         EncryptedMID TEXT UNIQUE);
    create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
    create table ChatRelation(ChatID INTEGER REFERENCES ChatInfo (ChatID), ContactID INTEGER REFERENCES Contact (ContactID),
                              PGRole INTEGER);
    create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER, Direction INTEGER, Type INTEGER,
                        ChatID INTEGER REFERENCES ChatInfo (ChatID), ContactID INTEGER REFERENCES Contact (ContactID),
                        Token INTEGER);
    create table Messages(EventID INTEGER PRIMARY KEY REFERENCES Events (EventID), Type INTEGER, Status INTEGER,
                          Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT, PGIsLiked INTEGER);
    create table Calls(EventID INTEGER PRIMARY KEY REFERENCES Events (EventID), Type INTEGER, Status INTEGER,
                       Duration INTEGER);
    create table LikeRelation(LikeEventID INTEGER REFERENCES Events (EventID) ON DELETE CASCADE, MessageToken INTEGER);
    create table DownloadFile(EventID INTEGER REFERENCES Events (EventID), Path TEXT);
    create table EventsMetaData(EventID INTEGER REFERENCES Events (EventID) ON DELETE CASCADE, Value TEXT);
    create table Versions(VersionNumber TEXT, TimeStamp INT);
    create table Settings(Title TEXT, Value TEXT);
    insert into Versions values ('69.0.0.0', 1);
    insert into Settings values ('ViberVersion', '27.3.0.2');
    insert into Contact values (1, 'Me', '', '+375000000001', 'mid-me', null),
                               (2, 'Alice', '', '+375000000002', 'mid-alice', 'enc-alice'),
                               (3, 'Bob', '', '+375000000003', 'mid-bob', null),
                               (4, 'Dave', '', '+375000000005', null, 'enc-dave'),
                               (6, 'Eve', '', '', 'mid-eve', null);
    insert into ChatInfo values (10, '', null, 0, 255), (20, 'Family', 7001, 4, 255);
    insert into ChatRelation values (10, 1, 1), (10, 2, 1), (20, 1, 2), (20, 2, 1), (20, 3, 1);
    insert into Events values (1, 1765000000000, 0, 0, 10, 2, 1000), (2, 1765000060000, 0, 0, 10, 2, 1001),
                              (3, 1765000120000, 1, 0, 10, 1, 1002), (4, 1765000180000, 0, 0, 20, 3, 1003),
                              (5, 1765000190000, 0, 3, 10, 2, 5000000001), (6, 1764000000000, 0, 1, 10, 2, 1005);
    insert into Messages values (1, 1, 2, 'Привет', null, '', '', null), (2, 2, 2, '', null, '', '', null),
                                (3, 1, 2, 'hi', null, '', '', null), (4, 1, 2, 'family news', null, '', '', null),
                                (5, null, 2, '1002', null, '', '', 1);
    insert into Calls values (6, 0, 6, 0);
    insert into LikeRelation values (5, 1002);
    insert into DownloadFile values (2, 'photo');
    insert into EventsMetaData values (2, 'x');";

/// The same account after Viber 29.7 (schema 83), numbered anew: Alice 7, Bob 5, Carol 8 joined the family
/// and Bob left it, Dave (9) now known by his MID too, Eve gone and Fay with the empty number Eve had, the direct chat is 15 and the family 25; "hi" was deleted, a message came.
const PROFILE_83_ANEW: &str = "
    create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT UNIQUE, MID TEXT UNIQUE,
                         EncryptedMID TEXT UNIQUE);
    create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
    create table ChatRelation(ChatID INTEGER REFERENCES ChatInfo (ChatID), ContactID INTEGER REFERENCES Contact (ContactID),
                              PGRole INTEGER);
    create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER NOT NULL, Direction INTEGER NOT NULL,
                        ChatID INTEGER REFERENCES ChatInfo (ChatID), ContactID INTEGER REFERENCES Contact (ContactID),
                        Token INTEGER NOT NULL, MessageType INTEGER, MessageStatus INTEGER, Body TEXT, Info TEXT,
                        PayloadPath TEXT, ThumbnailPath TEXT);
    create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, ChatID INTEGER NOT NULL,
                           MessageToken INTEGER NOT NULL, ContactID INTEGER REFERENCES Contact (ContactID) ON DELETE CASCADE,
                           ReactionType TEXT NOT NULL, TimeStamp INTEGER NOT NULL, Token INTEGER NOT NULL DEFAULT 0,
                           UNIQUE (ChatID, MessageToken, ContactID));
    create table DownloadFile(EventID INTEGER REFERENCES Events (EventID), Path TEXT);
    create table EventsMetaData(EventID INTEGER REFERENCES Events (EventID) ON DELETE CASCADE, Value TEXT);
    create table Versions(VersionNumber TEXT, TimeStamp INT);
    create table Settings(Title TEXT, Value TEXT);
    insert into Versions values ('69.0.0.0', 1), ('83.0.0.0', 2);
    insert into Settings values ('ViberVersion', '29.7.0.15');
    insert into Contact values (1, 'Me', '', '+375000000001', 'mid-me', null),
                               (5, 'Bob', '', '+375000000003', 'mid-bob', null),
                               (7, 'Alice', '', '+375000000002', 'mid-alice', 'enc-alice'),
                               (8, 'Carol', '', '+375000000004', 'mid-carol', null),
                               (9, 'Dave', '', null, 'mid-dave', 'enc-dave'),
                               (10, 'Fay', '', '', 'mid-fay', null);
    insert into ChatInfo values (15, '', null, 0, 255), (25, 'Family', 7001, 4, 255);
    insert into ChatRelation values (15, 1, 1), (15, 7, 1), (25, 1, 2), (25, 7, 1), (25, 8, 1);
    insert into Events values (1, 1765000180000, 0, 25, 5, 1003, 1, 2, 'family news', null, '', ''),
                              (2, 1765000000000, 0, 15, 7, 1000, 1, 2, 'Привет', null, '', ''),
                              (3, 1765000060000, 0, 15, 7, 1001, 2, 2, '', null, '', ''),
                              (4, 1765000240000, 0, 15, 7, 1004, 1, 2, 'новое', null, '', '');
    insert into Reactions values (1, 15, 1000, 7, '1', 1765000200000, 0);
    insert into DownloadFile values (3, 'photo');
    insert into EventsMetaData values (3, 'x');";

#[test]
#[allow(clippy::too_many_lines, reason = "one scenario checked step by step")]
fn a_copy_of_viber_27_follows_the_profile_of_viber_29_numbered_anew() {
    let mut v = Viber::with_history(COPY_69_FK);
    let r = &v.backup(&[])[0];
    assert_eq!(r["messages"].as_i64(), Some(5), "in 27.x a call is a message too (spec 016 T015)");
    v.replace(PROFILE_83_ANEW);
    let r = &v.backup(&[])[0];
    assert_eq!(
        (r["messages"].as_i64(), r["new_messages"].as_i64(), r["deleted"].as_i64()),
        (Some(6), Some(1), Some(1)),
        "{r}"
    );
    let m = v.manifest();
    let acc = &m["accounts"][0];
    assert_eq!(acc["schema_version"].as_i64(), Some(83));
    assert!(v.backup_dir().join(acc["schema_changes"][0]["previous"].as_str().unwrap()).is_file());
    let con = rusqlite::Connection::open(v.history()).unwrap();
    let ok: String = con.query_row("pragma integrity_check", [], |r| r.get(0)).unwrap();
    let broken: i64 = con.query_row("select count(*) from pragma_foreign_key_check", [], |r| r.get(0)).unwrap();
    let kept: (i64, i64) = con
        .query_row("select (select count(*) from DownloadFile), (select count(*) from EventsMetaData)", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    let members: Vec<(i64, i64, String)> = con
        .prepare("select ChatID, ContactID, Change from ViberdbMembers order by Change")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    assert_eq!((ok.as_str(), broken, kept), ("ok", 0, (1, 1)));
    assert_eq!(members, [(25, 8, "joined".into()), (25, 5, "left".into())]);
    let people: Vec<(i64, String, Option<String>)> = con
        .prepare("select ContactID, Name, Number from Contact where Name in ('Dave', 'Eve') order by ContactID")
        .unwrap()
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .unwrap()
        .map(|x| x.unwrap())
        .collect();
    // Dave is found by his encrypted MID; the profile lost his number, the copy keeps it (004 FR-027)
    assert_eq!(
        people,
        [(6, "Eve".into(), None), (9, "Dave".into(), Some("+375000000005".into()))],
        "Dave by his encrypted MID, with the number of the copy; Eve kept"
    );
    drop(con);
    let chats: Vec<(i64, String)> = v
        .on_copy(&["--format", "json", "chats", "--all"])
        .iter()
        .map(|c| (c["id"].as_i64().unwrap(), c["name"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(chats, [(15, "Alice".into()), (25, "Family".into())], "the chats of the profile, nothing else");
    let alice = v.on_copy(&["--format", "json", "messages", "Alice", "--reactions"]);
    let got: Vec<(&str, &str, &str)> = alice
        .iter()
        .map(|m| {
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("-");
            (s("type"), s("sender"), s("deleted_for"))
        })
        .collect();
    assert_eq!(
        got,
        [
            ("call", "Alice", "-"),
            ("text", "Alice", "-"),
            ("photo", "Alice", "-"),
            ("text", "me", "me"),
            ("reaction", "Alice", "-"),
            ("reaction", "Alice", "-"),
            ("text", "Alice", "-")
        ]
    );
}

/// `backup DIR --follow` running on the profile of the test, its stderr read line by line.
struct Following {
    child: std::process::Child,
    err: std::sync::mpsc::Receiver<String>,
}

impl Following {
    fn start(v: &Viber, every: &str) -> Following {
        let mut child = Command::new(BIN)
            .args(["--profile", v.profile.to_str().unwrap(), "--format", "json", "backup"])
            .arg(v.backup_dir())
            .args(["--follow", "--every", every])
            .env("XDG_CACHE_HOME", v.cache())
            // the config of the test, never the one of the user (it may serve the web interface on its port)
            .env("VIBERDB_CONFIG", v.dir.path().join("config.toml"))
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, err) = std::sync::mpsc::channel();
        let stderr = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            use std::io::BufRead;
            for l in std::io::BufReader::new(stderr).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let f = Following { child, err };
        f.stderr_until("up to date", 30);
        f
    }

    fn stderr_until(&self, needle: &str, secs: u64) -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        let mut seen = Vec::new();
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            let Ok(l) = self.err.recv_timeout(left) else { break };
            let found = l.contains(needle);
            seen.push(l);
            if found {
                return seen;
            }
        }
        panic!("no '{needle}' on stderr within {secs} s: {seen:?}");
    }

    /// SIGTERM, then the exit code.
    #[cfg(unix)]
    fn stop(mut self) -> Option<i32> {
        let pid = self.child.id().to_string();
        assert!(Command::new("kill").args(["-TERM", &pid]).status().unwrap().success());
        self.stderr_until("stopped", 30);
        self.child.wait().unwrap().code()
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Waits until `ok` holds for the messages of Alice in the copy.
fn copy_until(v: &Viber, what: &str, ok: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        // the first run writes the manifest before the history: until then the copy is not readable
        let dir = v.backup_dir();
        let (rc, out, _) = v.bare(&[
            "--profile",
            "/nonexistent",
            "--machine-id",
            "other",
            "--backup",
            dir.to_str().unwrap(),
            "--format",
            "json",
            "messages",
            "Alice",
        ]);
        if rc == 0 {
            let copy: Vec<Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
            if ok(&copy) {
                return copy;
            }
        }
        assert!(std::time::Instant::now() < deadline, "the copy has not {what} within 30 s");
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

#[test]
fn follow_keeps_a_message_deleted_soon_after_it_came() {
    let mut v = Viber::new();
    let f = Following::start(&v, "1");
    copy_until(&v, "the history", |c| c.len() == 3);
    v.writes(NEW_MESSAGE);
    copy_until(&v, "the new message", |c| texts(c).contains(&"новое".to_string()));
    v.writes("delete from Events where Token = 1004");
    assert!(!texts(&v.live(&["--format", "json", "messages", "Alice"])).contains(&"новое".to_string()));
    let copy = copy_until(&v, "the mark", |c| c.iter().any(|m| m["text"] == "новое" && m["deleted_for"] == "me"));
    assert_eq!(copy.len(), 4);
    // nothing written while Viber does not write
    std::thread::sleep(std::time::Duration::from_secs(2));
    let before = snapshot(&v.backup_dir());
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(snapshot(&v.backup_dir()), before);
    drop(f);
}

#[cfg(unix)]
#[test]
fn a_stop_writes_the_changes_not_yet_in_the_copy() {
    let mut v = Viber::new();
    let f = Following::start(&v, "3600");
    copy_until(&v, "the history", |c| c.len() == 3);
    v.writes(NEW_MESSAGE);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 3, "not before an hour");
    assert_eq!(f.stop(), Some(0));
    assert!(texts(&v.on_copy(&["--format", "json", "messages", "Alice"])).contains(&"новое".to_string()));
    assert_eq!(check(&v, false), (0, vec![]));
}

/// A raw HTTP request to the server on `port`; (status, head, body).
fn http(port: u16, path: &str, cookie: Option<&str>) -> (u16, String, String) {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let cookie = cookie.map(|c| format!("Cookie: {c}\r\n")).unwrap_or_default();
    write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{cookie}\r\n").unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    let (head, body) = out.split_once("\r\n\r\n").unwrap_or((&out, ""));
    (head.split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(0), head.to_string(), body.to_string())
}

/// The session the key of `link` gives.
fn session(port: u16, link: &str) -> String {
    let key = link.split("/?key=").nth(1).unwrap().trim();
    let (status, head, _) = http(port, &format!("/?key={key}"), None);
    assert_eq!(status, 303, "{head}");
    head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().to_string()
}

/// Spec 022 FR-034: the browser keeps the session of the service, so the address without the secret is a bookmark for
/// every computer with the service; a link with the secret of another one works too once the browser was let in.
fn the_address_is_a_bookmark(port: u16, cookie: &str) {
    let (status, head, _) = http(port, "/", Some(cookie));
    assert!(status == 200 && head.contains("Max-Age=34560000"), "the page renews the session: {head}");
    let (_, head, _) = http(port, "/api/tools", Some(cookie));
    assert!(!head.contains("Set-Cookie"), "only the page: {head}");
    let other = format!("/?key={}", "ab".repeat(32));
    let (status, head, _) = http(port, &other, Some(cookie));
    assert!(status == 303 && head.contains("Location: /"), "the link of another computer: {head}");
    let (status, _, body) = http(port, &other, None);
    assert!(status == 403 && body.contains("viberdb web") && !body.contains("<p hidden>"), "{body}");
}

/// Spec 022 User Story 8: `[backup] web` makes `backup --follow` serve the interface of its copy on a fixed
/// port with a kept secret; `viberdb web --link` prints the link, `--new-secret` ends the old sessions.
#[test]
fn the_service_serves_the_web_interface_of_its_copy() {
    let v = Viber::new();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    fs::write(v.dir.path().join("config.toml"), format!("[backup]\nweb = true\nweb_port = {port}\n")).unwrap();
    let f = Following::start(&v, "1");
    copy_until(&v, "the history", |c| c.len() == 3);
    let (rc, link, err) = v.bare(&["web", "--link"]);
    assert_eq!((rc, err.as_str()), (0, ""), "the service serves it: {link}");
    assert!(link.starts_with(&format!("http://127.0.0.1:{port}/?key=")), "{link}");
    let secret = fs::read_to_string(v.dir.path().join("web-secret")).unwrap();
    assert!(link.contains(secret.trim()), "the kept secret");
    let cookie = session(port, &link);
    let (status, _, body) = http(port, "/api/about", Some(&cookie));
    assert!(status == 200 && body.contains("\"source\":\"backup\"") && body.contains("\"service\":true"), "{body}");
    assert_eq!(http(port, "/api/tools", None).0, 403, "nothing without the session");
    the_address_is_a_bookmark(port, &cookie);
    // a new secret: the old session ends, the new link works
    let (rc, new_link, _) = v.bare(&["web", "--new-secret"]);
    assert_eq!(rc, 0);
    assert_ne!(new_link, link);
    assert_eq!(http(port, "/api/tools", Some(&cookie)).0, 403, "the old session ended");
    let cookie = session(port, &new_link);
    assert_eq!(http(port, "/api/tools", Some(&cookie)).0, 200);
    // `viberdb web` with no source opens the server of the service
    let (rc, _, err) = v.bare(&["web", "--no-open"]);
    assert!(rc == 0 && err.contains(&format!("already open at http://127.0.0.1:{port}/")), "{err}");
    drop(f);
    let (rc, _, err) = v.bare(&["web", "--link"]);
    assert!(rc == 0 && err.contains("does not serve the web interface now"), "{err}");
}

#[test]
fn follow_options() {
    let v = Viber::new();
    let dir = v.backup_dir();
    let d = dir.to_str().unwrap();
    let (rc, _, err) = v.run(&["backup", d, "--follow", "--every", "0"]);
    assert_eq!((rc, err.trim()), (1, "viberdb: --every must be between 1 and 3600 seconds"));
    let (rc, _, err) = v.run(&["backup", d, "--every", "5"]);
    assert!(rc == 1 && err.contains("--follow"), "--every needs --follow: {err}");
    let (rc, _, err) = v.run(&["backup", d, "--follow", "--check"]);
    assert!(rc == 1 && err.contains("cannot be used with"), "{err}");
}

/// A source merged by a version that took less from it is merged once more, and only once.
fn a_source_an_older_version_took_less_from(v: &Viber, src: &str) {
    let manifest = v.backup_dir().join("viberdb-backup.json");
    let text = fs::read_to_string(&manifest).unwrap();
    assert!(text.contains("|sides"), "{text}");
    fs::write(&manifest, text.replace("|sides", "")).unwrap();
    assert!(v.backup(&["--add", src])[1]["bytes"].as_i64() > Some(0));
    assert_eq!(v.backup(&["--add", src])[1]["bytes"].as_i64(), Some(0));
}

#[test]
fn an_account_only_a_source_has_gets_its_own_history() {
    // the other machine had two accounts; this profile has the first one only (spec 004 FR-004)
    let v = Viber::new();
    let config = rusqlite::Connection::open(v.profile.join("config.db")).unwrap();
    config.execute(&format!("insert into Accounts values ('{OTHER}', 'Work', {TIMESTAMP}, 0)"), []).unwrap();
    sample::write_live(&v.profile.join(OTHER), &v.enc_db, None);
    v.backup(&[]);
    let source = v.dir.path().join("source");
    fs::rename(v.backup_dir(), &source).unwrap();
    fs::create_dir(v.backup_dir()).unwrap();
    config.execute(&format!("delete from Accounts where ID = '{OTHER}'"), []).unwrap();
    drop(config);
    fs::remove_dir_all(v.profile.join(OTHER)).unwrap();
    let src = source.to_str().unwrap();

    let rows = v.backup(&["--add", src]);
    let got: Vec<(&str, i64)> =
        rows.iter().map(|r| (r["account"].as_str().unwrap(), r["added_messages"].as_i64().unwrap())).collect();
    assert_eq!(got, [(PHONE, 0), (OTHER, 4)], "{rows:?}");
    let other = v.on_copy(&["--account", OTHER, "--format", "json", "chats"]);
    assert_eq!(other.len(), 2);
    let entry = |m: &Value| m["accounts"].as_array().unwrap().iter().find(|a| a["id"] == OTHER).unwrap().clone();
    assert_eq!(entry(&v.manifest())["in_profile"].as_bool(), Some(false));
    // the same source again and a run from the profile alone change nothing of that account
    let before = fs::read(v.backup_dir().join(entry(&v.manifest())["history"].as_str().unwrap())).unwrap();
    let rows = v.backup(&["--add", src]);
    assert_eq!(rows[1]["bytes"].as_i64(), Some(0), "{rows:?}");
    v.backup(&[]);
    assert_eq!(fs::read(v.backup_dir().join(entry(&v.manifest())["history"].as_str().unwrap())).unwrap(), before);
    assert_eq!(check(&v, false), (0, vec![]));

    a_source_an_older_version_took_less_from(&v, src);

    // no profile on the machine (FR-024): the sources alone, with a warning; without --add it fails
    let empty = v.dir.path().join("no-profile");
    fs::create_dir(&empty).unwrap();
    let third = v.dir.path().join("third");
    fs::create_dir(&third).unwrap();
    let e = empty.to_str().unwrap();
    let (rc, out, err) = v.bare(&["--profile", e, "--format", "json", "backup", third.to_str().unwrap(), "--add", src]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("only the added sources"), "{err}");
    let accounts: Vec<String> = out
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["account"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(accounts, [PHONE, OTHER]);
    let (rc, _, _) = v.bare(&["--profile", e, "backup", third.to_str().unwrap()]);
    assert_eq!(rc, 1);

    // a profile whose config.db has no record of the account and no key: the same, and the reason is told
    let made_anew = v.dir.path().join("made-anew");
    fs::create_dir_all(made_anew.join(PHONE)).unwrap();
    fs::copy(v.profile.join("config.db"), made_anew.join("config.db")).unwrap();
    let config = rusqlite::Connection::open(made_anew.join("config.db")).unwrap();
    config.execute("delete from Accounts", []).unwrap();
    drop(config);
    sample::write_live(&made_anew.join(PHONE), &v.enc_db, None);
    let (e, d) = (made_anew.to_str().unwrap(), third.to_str().unwrap());
    let (rc, _, err) = v.bare(&["--profile", e, "backup", d, "--add", src]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("no activation time of the account") && err.contains("only the added sources"), "{err}");
    let (rc, _, err) = v.bare(&["--profile", e, "backup", d]);
    assert_eq!(rc, 1);
    assert!(err.contains("--key HEX"), "{err}");
}

#[test]
fn files_a_source_copy_has_come_from_it() {
    // spec 004 FR-011: the old copy has the report and the photo; after a reinstall the machine has
    // neither, and a new copy with --add the old one gets them from it, stored under the same names
    let v = with_files();
    let first = v.backup(&[]);
    let old = v.dir.path().join("old-copy");
    fs::rename(v.backup_dir(), &old).unwrap();
    fs::create_dir(v.backup_dir()).unwrap();
    for f in ["report.pdf", "photo.jpg"] {
        fs::remove_file(v.profile.join("ViberDownloads").join(f)).unwrap();
    }
    fs::remove_file(v.profile.join(PHONE).join("Avatars").join("av-alice")).unwrap();
    let alone = v.backup(&["--no-files"]);
    assert_eq!(alone[0]["files"].as_i64(), Some(0));
    fs::remove_dir_all(v.backup_dir()).unwrap();
    fs::create_dir(v.backup_dir()).unwrap();
    let rows = v.backup(&["--add", old.to_str().unwrap()]);
    let r = &rows[0];
    let theirs: Vec<(String, String, String)> = {
        let m: Value = serde_json::from_str(&fs::read_to_string(old.join("viberdb-backup.json")).unwrap()).unwrap();
        m["accounts"][0]["files"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["kind"] != "avatar")
            .map(|f| {
                let s = |k: &str| f[k].as_str().unwrap().to_string();
                (s("kind"), s("key"), s("path"))
            })
            .collect()
    };
    let mine: Vec<(String, String, String)> = manifest_files(&v).into_iter().filter(|f| f.0 != "avatar").collect();
    for f in &theirs {
        assert!(mine.contains(f), "{f:?} from the source: {mine:?}");
        assert_eq!(fs::read(v.backup_dir().join(&f.2)).unwrap(), fs::read(old.join(&f.2)).unwrap());
    }
    assert_eq!(r["missing_files"], first[0]["missing_files"], "the two the source lacks too: {r}");
    assert_eq!(stored_avatar(&v.backup_dir(), "contact-2").as_deref(), Some("alice"), "the avatar of the old copy");
    assert_eq!(check(&v, false), (0, vec![]));
    // again: nothing more
    let again = v.backup(&["--add", old.to_str().unwrap()]);
    assert_eq!(again[0]["files"].as_i64(), Some(0), "{again:?}");
}

/// `from` copied to `to` with everything in it.
fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// The content of the stored file of the message `token` of the kind `kind` in the copy at `dir`.
fn stored(dir: &Path, token: &str, kind: &str) -> Option<String> {
    let m: Value = serde_json::from_str(&fs::read_to_string(dir.join("viberdb-backup.json")).unwrap()).unwrap();
    let f = m["accounts"][0]["files"]
        .as_array()?
        .iter()
        .find(|f| {
            f["kind"] == kind && (f["token"] == token || f["token"].as_i64().is_some_and(|t| t.to_string() == token))
        })?
        .clone();
    fs::read_to_string(dir.join(f["path"].as_str()?)).ok()
}

/// The content of the stored avatar `key` (`contact-ID`, `chat-ID`) in the copy at `dir`.
fn stored_avatar(dir: &Path, key: &str) -> Option<String> {
    let m: Value = serde_json::from_str(&fs::read_to_string(dir.join("viberdb-backup.json")).unwrap()).unwrap();
    let f = m["accounts"][0]["files"].as_array()?.iter().find(|f| f["kind"] == "avatar" && f["key"] == key)?.clone();
    fs::read_to_string(dir.join(f["path"].as_str()?)).ok()
}

#[test]
fn files_a_profile_copy_has_come_from_it() {
    // spec 004 FR-011: the laptop (a copy of the profile with its downloads) has the report and the photo;
    // this machine lost them; a backup with --add the laptop gets them from it
    let v = with_files();
    let laptop = v.dir.path().join("laptop").join("ViberPC");
    copy_tree(&v.profile, &laptop);
    let alone = {
        let r = v.backup(&[]);
        fs::remove_dir_all(v.backup_dir()).unwrap();
        fs::create_dir(v.backup_dir()).unwrap();
        r[0]["missing_files"].as_i64().unwrap()
    };
    for f in ["report.pdf", "photo.jpg"] {
        fs::remove_file(v.profile.join("ViberDownloads").join(f)).unwrap();
    }
    // and the avatars of Alice and of the group (004 FR-025)
    fs::remove_file(v.profile.join(PHONE).join("Avatars").join("av-alice")).unwrap();
    fs::remove_file(v.profile.join(PHONE).join("Icons").join("icon-family.jpg")).unwrap();
    let r = &v.backup(&["--add", laptop.to_str().unwrap()])[0];
    assert_eq!(stored_avatar(&v.backup_dir(), "contact-2").as_deref(), Some("alice"), "{r}");
    assert_eq!(stored_avatar(&v.backup_dir(), "chat-20").as_deref(), Some("family"), "{r}");
    assert_eq!(stored(&v.backup_dir(), "2000", "file").as_deref(), Some("the report"), "{r}");
    assert_eq!(stored(&v.backup_dir(), "2001", "file").as_deref(), Some("a photo"), "{r}");
    assert_eq!(r["missing_files"].as_i64(), Some(alone), "the two the laptop lacks too: {r}");
    assert_eq!(check(&v, false), (0, vec![]));
    // again: nothing more
    let again = v.backup(&["--add", laptop.to_str().unwrap()]);
    assert_eq!(again[0]["files"].as_i64(), Some(0), "{again:?}");

    // no profile on this machine (FR-024): the account of the laptop gets its files too
    let empty = v.dir.path().join("no-profile");
    let other = v.dir.path().join("other-copy");
    fs::create_dir(&empty).unwrap();
    fs::create_dir(&other).unwrap();
    let (rc, _, err) = v.bare(&[
        "--profile",
        empty.to_str().unwrap(),
        "backup",
        other.to_str().unwrap(),
        "--add",
        laptop.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(stored(&other, "2000", "file").as_deref(), Some("the report"));
    assert_eq!(stored(&other, "2001", "thumbnail").as_deref(), Some("small"));
}

/// Every file under `dir` whose bytes hold `text`.
fn files_holding(dir: &Path, text: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for p in snapshot(dir).keys() {
        let bytes = fs::read(p).unwrap();
        if bytes.windows(text.len()).any(|w| w == text.as_bytes()) {
            out.push(p.clone());
        }
    }
    out
}

#[test]
fn what_the_owner_deleted_leaves_no_byte_in_the_copy() {
    // spec 020 SC-001: the owner's own message deleted for them, Alice's deleted for everyone by her
    let v = Viber::with_history(&format!(
        "{HISTORY}
         insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body) values
             (5, 1765000240000, 1, 10, 1, 1004, 1, 'MARKER-own-7f3a'),
             (6, 1765000300000, 0, 10, 2, 1005, 1, 'MARKER-theirs-91bc');"
    ));
    let config = v.dir.path().join("config.toml");
    let run = |v: &Viber, cfg: &str| {
        fs::write(&config, cfg).unwrap();
        let profile = v.profile.to_str().unwrap().to_string();
        let r = Command::new(BIN)
            .args(["--profile", &profile, "--format", "json", "backup", v.backup_dir().to_str().unwrap()])
            .env("XDG_CACHE_HOME", v.cache())
            .env("VIBERDB_CONFIG", &config)
            .output()
            .unwrap();
        assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    };
    let none = "[backup]\nkeep_own_deletions = \"none\"\n";
    let mut v = v;
    run(&v, "");
    assert!(!files_holding(&v.backup_dir(), "MARKER-own-7f3a").is_empty(), "kept while it is in Viber");
    v.writes(
        "delete from Events where Token = 1004; update Events set MessageType = 72, Body = null where Token = 1005;",
    );
    run(&v, "");
    assert!(!files_holding(&v.backup_dir(), "MARKER-own-7f3a").is_empty(), "kept by default");
    // the setting alone changed, Viber wrote nothing: the next run carries it out, the one after has nothing to do
    run(&v, none);
    assert_eq!(files_holding(&v.backup_dir(), "MARKER-own-7f3a"), Vec::<PathBuf>::new(), "no byte of it is left");
    let done = snapshot(&v.backup_dir());
    run(&v, none);
    assert_eq!(snapshot(&v.backup_dir()), done);
    let kept: Vec<String> = v
        .on_copy(&["--format", "json", "messages", "Alice"])
        .iter()
        .map(|m| {
            format!(
                "{}|{}",
                m["text"].as_str().unwrap_or(""),
                m.get("deleted_for").and_then(Value::as_str).unwrap_or("-")
            )
        })
        .collect();
    assert!(kept.contains(&"MARKER-theirs-91bc|everyone".to_string()), "what Alice deleted stays: {kept:?}");
    assert!(!kept.iter().any(|k| k.starts_with("MARKER-own")), "{kept:?}");
    assert_eq!(check(&v, false), (0, vec![]));
}

/// What Viber keeps beside the message 7: the state of its file and its metadata.
const MARKED_SIDES: &str = "
    create table DownloadFile(DownloadID TEXT, EventID INTEGER, Type INTEGER, DownloadStatus INTEGER,
                              TempFileName TEXT, Checksum TEXT, primary key(DownloadID, EventID, Type));
    create table EventsMetaData(EventID INTEGER, Type INTEGER, Value TEXT, primary key(EventID, Type));
    insert into DownloadFile values ('1010', 7, 1, 4, 'MARKER-forget-55aa', '');
    insert into EventsMetaData values (7, 3, 'MARKER-forget-55aa');";

#[test]
fn forget_leaves_no_byte_of_the_messages_in_the_copy() {
    // spec 020 SC-002: the message is in the current history (83) and in the one kept before Viber changed
    // the schema (69)
    let mut v = Viber::with_history(&format!(
        "{HISTORY_69}
         insert into Events values (7, 1765000400000, 0, 0, 10, 2, 1010);
         insert into Messages values (7, 1, 'MARKER-forget-55aa', null, '', '', null);
         {MARKED_SIDES}"
    ));
    v.backup(&[]);
    v.replace(&format!(
        "{HISTORY}
         insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
         values (7, 1765000400000, 0, 10, 2, 1010, 1, 'MARKER-forget-55aa');
         {MARKED_SIDES}"
    ));
    v.backup(&[]);
    let dir = v.backup_dir();
    let d = dir.to_str().unwrap();
    assert_eq!(files_holding(&dir, "MARKER-forget-55aa").len(), 2, "the current and the older history");
    let before = snapshot(&dir);

    let (rc, out, err) = v.bare(&["--format", "json", "forget", d, "--message", "1010", "--dry-run"]);
    assert_eq!(rc, 0, "{err}");
    let removed = |out: &str, place: &str| -> i64 {
        out.lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .find(|r| r["place"] == place)
            .and_then(|r| r["removed"].as_i64())
            .unwrap_or(-1)
    };
    assert_eq!((removed(&out, "history"), removed(&out, "older histories")), (1, 1), "{out}");
    assert_eq!(snapshot(&dir), before, "--dry-run changes nothing");

    let (rc, out, err) = v.bare(&["--format", "json", "forget", d, "--message", "1010"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("comes back at the next `backup`") || err.is_empty(), "{err}");
    assert_eq!(removed(&out, "history"), 1, "{out}");
    assert_eq!(files_holding(&dir, "MARKER-forget-55aa"), Vec::<PathBuf>::new(), "no byte of it is left");
    assert!(!texts(&v.on_copy(&["--format", "json", "messages", "Alice"])).iter().any(|t| t.starts_with("MARKER")));
    assert_eq!(check(&v, false), (0, vec![]));
    let (rc, _, err) = v.bare(&["forget", d]);
    assert_eq!(rc, 1);
    assert!(err.contains("at least one of"), "{err}");
}

/// HISTORY with posts in the community News (30), one of them with a marker text.
const WITH_NEWS: &str = "
    insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body) values
        (20, 1765000200000, 0, 30, 3, 2000, 1, 'MARKER-news-c41d'),
        (21, 1765000210000, 0, 30, 3, 2001, 1, 'more news');";

impl Viber {
    /// Writes the config of the test.
    fn config(&self, text: &str) {
        fs::write(self.dir.path().join("config.toml"), text).unwrap();
    }

    /// The ids of the chats of the copy.
    fn copy_chats(&self) -> Vec<i64> {
        let mut ids: Vec<i64> =
            self.on_copy(&["--format", "json", "chats", "--all"]).iter().filter_map(|c| c["id"].as_i64()).collect();
        ids.sort_unstable();
        ids
    }
}

#[test]
fn the_filter_keeps_only_the_chats_it_takes() {
    // spec 021 SC-001: no message, file or byte of a community in a copy that keeps direct chats and groups
    let v = Viber::with_history(&format!("{HISTORY}{WITH_NEWS}"));
    let kinds: Vec<(i64, String)> = v
        .live(&["--format", "json", "chats", "--all"])
        .iter()
        .map(|c| (c["id"].as_i64().unwrap(), c["kind"].as_str().unwrap().to_string()))
        .collect();
    assert!(kinds.contains(&(30, "community".to_string())), "{kinds:?}");
    let news: Vec<i64> =
        v.live(&["--format", "json", "chats", "--kind", "community"]).iter().filter_map(|c| c["id"].as_i64()).collect();
    assert_eq!(news, [30]);
    v.config("[backup]\nkinds = [\"direct\", \"group\"]\n");
    let rows = v.backup(&[]);
    assert_eq!(rows[0]["messages"].as_i64(), Some(4), "{rows:?}");
    assert_eq!(v.copy_chats(), [10, 20]);
    assert_eq!(files_holding(&v.backup_dir(), "MARKER-news-c41d"), Vec::<PathBuf>::new(), "no byte of it");
    assert_eq!(v.manifest()["accounts"][0]["filter"].as_str(), Some("kinds=direct\u{1f}group;include=;exclude="));
    assert_eq!(check(&v, false), (0, vec![]));

    // the options of a run replace the config: only News
    let (rc, out, err) = v.run(&[
        "--format",
        "json",
        "backup",
        v.backup_dir().to_str().unwrap(),
        "--dry-run",
        "--kinds",
        "none",
        "--include",
        "News",
    ]);
    assert_eq!(rc, 0, "{err}");
    let r: Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    let got: Vec<i64> = ["chats_taken", "messages_taken", "chats_skipped", "messages_skipped", "copy_chats_skipped"]
        .iter()
        .map(|k| r[k].as_i64().unwrap())
        .collect();
    assert_eq!(got, [1, 2, 2, 4, 2], "{r}");
    assert_eq!(v.copy_chats(), [10, 20], "--dry-run changes nothing");

    // a name that names no chat: a note, and the run goes on
    v.config("[backup]\nexclude = [\"Nobody\"]\n");
    let (rc, _, err) = v.run(&["backup", v.backup_dir().to_str().unwrap()]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("backup filter: exclude: no chat is named 'Nobody'"), "{err}");
}

#[test]
fn a_chat_excluded_later_stays_as_it_was() {
    // spec 021 US2: the copy keeps what it had of an excluded chat, unmarked, and takes nothing new of it
    let mut v = Viber::new();
    v.backup(&[]);
    v.config("[backup]\nexclude = [\"Family\"]\n");
    v.writes(
        "delete from Events where Token = 1003;
         insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
         values (6, 1765000300000, 0, 20, 3, 1006, 1, 'later in the family');",
    );
    v.backup(&[]);
    let family = |v: &Viber| -> Vec<(String, bool)> {
        v.on_copy(&["--format", "json", "messages", "Family"])
            .iter()
            .map(|m| (m["text"].as_str().unwrap_or("").to_string(), m.get("deleted_for").is_some()))
            .collect()
    };
    assert_eq!(family(&v), [("family news".to_string(), false)], "not marked, nothing new");
    assert_eq!(check(&v, false), (0, vec![]));
    // included again: what Viber has now comes in; what it lost meanwhile is marked as a deletion of Viber
    v.config("");
    v.backup(&[]);
    assert_eq!(family(&v), [("family news".to_string(), true), ("later in the family".to_string(), false)]);
}

#[test]
fn a_change_only_in_a_skipped_chat_writes_nothing() {
    // spec 021 FR-006, SC-005: the service updates the copy after Viber writes; a post in a skipped community
    // writes nothing, a message in a kept chat does
    let mut v = Viber::with_history(&format!("{HISTORY}{WITH_NEWS}"));
    v.config("[backup]\nkinds = [\"direct\", \"group\"]\n");
    v.backup(&[]);
    let before = snapshot(&v.backup_dir());
    v.writes(
        "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
         values (22, 1765000400000, 0, 30, 3, 2002, 1, 'a new post');",
    );
    let rows = v.backup(&[]);
    assert_eq!(rows[0]["bytes"].as_i64(), Some(0), "{rows:?}");
    assert_eq!(snapshot(&v.backup_dir()), before);
    v.writes(NEW_MESSAGE);
    let rows = v.backup(&[]);
    assert_eq!(rows[0]["new_messages"].as_i64(), Some(1), "{rows:?}");
}

#[test]
fn a_source_brings_nothing_the_filter_skips() {
    // spec 021 FR-005: the old copy has the community; with the filter a new copy takes nothing of it from
    // the source, whether the profile has the community or not
    let mut v = Viber::with_history(&format!("{HISTORY}{WITH_NEWS}"));
    v.backup(&[]);
    let source = v.dir.path().join("source");
    fs::rename(v.backup_dir(), &source).unwrap();
    let src = source.to_str().unwrap();
    v.config("[backup]\nkinds = [\"direct\", \"group\"]\n");
    for profile_has_it in [true, false] {
        if !profile_has_it {
            v.replace(&HISTORY.replace(", (30, 'News', 7002, 4, 3, null)", "").replace(", (30, 1, 1)", ""));
        }
        let _ = fs::remove_dir_all(v.backup_dir());
        fs::create_dir(v.backup_dir()).unwrap();
        v.backup(&["--add", src]);
        assert_eq!(v.copy_chats(), [10, 20], "profile has the community: {profile_has_it}");
        assert_eq!(files_holding(&v.backup_dir(), "MARKER-news-c41d"), Vec::<PathBuf>::new(), "{profile_has_it}");
    }
}

/// `forget` on the copy of the test; (code, records, stderr).
fn forget(v: &Viber, args: &[&str]) -> (i32, Vec<Value>, String) {
    let dir = v.backup_dir();
    let (rc, out, err) = v.bare(&[&["--format", "json", "forget", dir.to_str().unwrap()], args].concat());
    (rc, out.lines().map(|l| serde_json::from_str(l).unwrap()).collect(), err)
}

/// What the records of `forget` say left `place`.
fn removed(rows: &[Value], place: &str) -> i64 {
    rows.iter().find(|r| r["place"] == place).and_then(|r| r["removed"].as_i64()).unwrap_or(-1)
}

#[test]
fn forget_refuses_an_empty_filter_and_an_unknown_chat() {
    let v = Viber::new();
    v.backup(&[]);
    let before = snapshot(&v.backup_dir());
    // a variable of a script that is not set must not choose everything
    for args in [["--since", ""], ["--until", ""], ["--chat", ""], ["--chat", " "], ["--origin", ""]] {
        let (rc, rows, err) = forget(&v, &args);
        assert_eq!((rc, rows.len()), (1, 0), "{args:?}: {rows:?}");
        assert!(err.contains(&format!("{} is empty; nothing was removed", args[0])), "{err}");
    }
    // one name that fits nothing stops the whole run, also with others that fit
    let (rc, rows, err) = forget(&v, &["--chat", "Alice", "--chat", "Alicia"]);
    assert_eq!((rc, rows.len()), (1, 0), "{rows:?}");
    assert!(err.contains("no chat matches 'Alicia'"), "{err}");
    // a part of the names of two chats
    let (rc, rows, err) = forget(&v, &["--chat", "l"]);
    assert_eq!((rc, rows.len()), (1, 0), "{rows:?}");
    assert!(err.contains("2 chats match 'l', use the id"), "{err}");
    assert_eq!(snapshot(&v.backup_dir()), before);
}

#[test]
fn forget_a_chat_of_one_account_of_several() {
    let v = Viber::new();
    let config = rusqlite::Connection::open(v.profile.join("config.db")).unwrap();
    config.execute(&format!("insert into Accounts values ('{OTHER}', 'Work', {TIMESTAMP}, 0)"), []).unwrap();
    sample::write_live(&v.profile.join(OTHER), &v.enc_db, None);
    v.backup(&[]);
    let out = v.dir.path().join("export");
    let out = out.to_str().unwrap();
    let (rc, _, err) = v.run(&["--account", OTHER, "export", "--output", out, "10"]);
    assert_eq!(rc, 0, "{err}");
    let before = snapshot(&v.backup_dir());
    // chat 10 is another chat in each account
    let refused: [(&[&str], &str); 5] = [
        (
            &["--chat", "10"],
            "'10' is a chat in several accounts (375000000001, 375000000009); choose one with --account",
        ),
        (&["--chat", "Alice", "--dry-run"], "is a chat in several accounts"),
        (&["--chat", "10", "--account", "1"], "account 1 is not in the backup"),
        (&["--chat", "10", "--account", ""], "--account is empty; nothing was removed"),
        (&["--chat", "10", "--account", PHONE, "--export", out], "is an export of another account"),
    ];
    for (args, why) in refused {
        let (rc, rows, err) = forget(&v, args);
        assert_eq!((rc, rows.len()), (1, 0), "{args:?}: {rows:?}");
        assert!(err.contains(why), "{args:?}: {err}");
    }
    assert_eq!(snapshot(&v.backup_dir()), before);
    let phone = format!("+{OTHER}");
    let (rc, rows, err) = forget(&v, &["--chat", "10", "--account", &phone, "--export", out]);
    assert_eq!(rc, 0, "{err}");
    assert!(removed(&rows, "history") > 0 && removed(&rows, "export chat 10") > 0, "{rows:?}");
    assert!(rows.iter().all(|r| r["account"] != PHONE), "{rows:?}");
    let chats = |account: &str| v.on_copy(&["--account", account, "--format", "json", "chats"]).len();
    assert_eq!((chats(PHONE), chats(OTHER)), (2, 1));
    // now one account has it: no need to name the account
    let (rc, rows, err) = forget(&v, &["--chat", "10"]);
    assert_eq!(rc, 0, "{err}");
    assert!(rows.iter().any(|r| r["account"] == PHONE && r["place"] == "history"), "{rows:?}");
    assert_eq!((chats(PHONE), chats(OTHER)), (1, 1));
}

#[test]
fn forget_in_an_export_takes_the_chat_named_and_no_other() {
    let v = Viber::new();
    v.backup(&[]);
    let out = v.dir.path().join("export");
    let out = out.to_str().unwrap();
    let (rc, _, err) = v.run(&["export", "--output", out, "10", "20"]);
    assert_eq!(rc, 0, "{err}");
    let run = |args: &[&str]| {
        let (rc, text, err) = v.bare(&[&["--format", "json", "forget", "--export", out, "--dry-run"], args].concat());
        let places: Vec<String> = text
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["place"].as_str().unwrap().to_string())
            .collect();
        (rc, places, err)
    };
    assert_eq!(run(&["--chat", "alice"]).1, ["export chat 10"]);
    assert_eq!(run(&["--chat", "20"]).1, ["export chat 20"]);
    // "l" is a part of both names: it took both chats
    let (rc, places, err) = run(&["--chat", "l"]);
    assert_eq!((rc, places.len()), (1, 0), "{err}");
    assert!(err.contains("2 chats match"), "{err}");
    let (rc, _, err) = run(&["--chat", "+375 29 000 00 99"]);
    assert_eq!(rc, 1);
    assert!(err.contains("an export knows its chats by id and name"), "{err}");
}

#[test]
fn a_missing_or_damaged_history_stops_the_backup() {
    let mut v = Viber::new();
    v.backup(&[]);
    let (history, whole) = (v.history(), fs::read(v.history()).unwrap());
    let d = v.backup_dir();
    let d = d.to_str().unwrap();
    let manifest = v.manifest();
    fs::remove_file(&history).unwrap();
    let (rc, _, err) = v.run(&["backup", d]);
    assert_eq!(rc, 1);
    assert!(err.contains("is missing: the history of the copy"), "{err}");
    assert_eq!(v.manifest(), manifest, "nothing was changed");
    // damaged: the pages after the first are zeros
    let mut damaged = whole.clone();
    damaged[4096..].fill(0);
    fs::write(&history, &damaged).unwrap();
    v.writes(NEW_MESSAGE);
    let (rc, _, err) = v.run(&["backup", d]);
    assert_eq!(rc, 1);
    assert!(err.contains("is damaged. Put a whole file back"), "{err}");
    assert_eq!(fs::read(&history).unwrap(), damaged);
    // the file put back: the run goes on
    fs::write(&history, &whole).unwrap();
    assert_eq!(v.backup(&[])[0]["new_messages"], 1);
    // --force starts anew
    fs::remove_file(v.history()).unwrap();
    let r = &v.backup(&["--force"])[0];
    assert_eq!(r["new_messages"], r["messages"], "{r}");
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn forget_a_kind_takes_the_chats_whole() {
    // spec 021 US4: the communities of the copy leave with their record; the filter still takes them, so
    // forget warns that the next backup brings them back
    let v = Viber::with_history(&format!("{HISTORY}{WITH_NEWS}"));
    v.backup(&[]);
    let before = snapshot(&v.backup_dir());
    let (rc, rows, err) = forget(&v, &["--kind", "community", "--dry-run"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!((removed(&rows, "history"), removed(&rows, "chats")), (2, 1), "{rows:?}");
    assert_eq!(snapshot(&v.backup_dir()), before, "--dry-run changes nothing");
    let (rc, _, err) = forget(&v, &["--kind", "community"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("1 chats left the copy that the chat filter still takes"), "{err}");
    assert_eq!(v.copy_chats(), [10, 20]);
    assert_eq!(files_holding(&v.backup_dir(), "MARKER-news-c41d"), Vec::<PathBuf>::new());
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn forget_what_the_filter_skips_and_emptied_chats() {
    // with the filter skipping communities: --excluded, and no warning
    let v = Viber::with_history(&format!("{HISTORY}{WITH_NEWS}"));
    v.backup(&[]);
    v.config("[backup]\nkinds = [\"direct\", \"group\"]\n");
    let (rc, rows, err) = forget(&v, &["--excluded"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(removed(&rows, "chats"), 1, "{rows:?}");
    assert!(!err.contains("still takes"), "{err}");
    assert_eq!(v.copy_chats(), [10, 20]);
    // a chat whose last message goes leaves too
    let (rc, rows, err) = forget(&v, &["--message", "1003"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(removed(&rows, "chats"), 1, "{rows:?}");
    assert_eq!(v.copy_chats(), [10]);
    // the new options are for the copy only
    let (rc, _, err) = v.bare(&["forget", "--export", "/nowhere", "--kind", "group"]);
    assert_eq!(rc, 1);
    assert!(err.contains("apply to the backup copy only"), "{err}");
}

#[test]
fn forget_what_a_source_brought() {
    // spec 021 FR-012: a copy records which source brought a message; --origin and --from-sources find it
    let mut v = Viber::with_history(&format!(
        "{HISTORY}
         insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
         values (9, 1765000500000, 0, 10, 2, 3000, 1, 'MARKER-source-6e2b');"
    ));
    v.backup(&[]);
    let source = v.dir.path().join("source");
    fs::rename(v.backup_dir(), &source).unwrap();
    fs::create_dir(v.backup_dir()).unwrap();
    v.replace(HISTORY);
    let src = source.to_str().unwrap();
    v.backup(&["--add", src]);
    let dir = v.backup_dir();
    let (rc, out, err) = v.bare(&["--format", "json", "info", "--backup", dir.to_str().unwrap()]);
    assert_eq!(rc, 0, "{err}");
    let info: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(info["accounts"][0]["origins"], serde_json::json!([src]), "{info}");
    let (_, rows, _) = forget(&v, &["--origin", "/elsewhere", "--dry-run"]);
    assert_eq!(removed(&rows, "history"), 0, "another source brought nothing");
    let (_, rows, _) = forget(&v, &["--from-sources", "--dry-run"]);
    assert_eq!(removed(&rows, "history"), 1, "{rows:?}");
    let (rc, rows, err) = forget(&v, &["--origin", src]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!((removed(&rows, "history"), removed(&rows, "chats")), (1, -1), "the chat keeps its messages");
    assert_eq!(files_holding(&v.backup_dir(), "MARKER-source-6e2b"), Vec::<PathBuf>::new());
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn forget_files_only_keeps_the_messages() {
    // spec 021 FR-011: the files leave, the messages stay, and backup does not copy the files again
    let v = with_files();
    v.backup(&[]);
    let files = manifest_files(&v).iter().filter(|f| f.0 != "avatar").count();
    let (rc, rows, err) = forget(&v, &["--chat", "Alice", "--files-only"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(removed(&rows, "files"), i64::try_from(files).unwrap(), "{rows:?}");
    assert!(manifest_files(&v).iter().all(|f| f.0 == "avatar"), "{:?}", manifest_files(&v));
    assert_eq!(v.on_copy(&["--format", "json", "messages", "Alice"]).len(), 7, "the messages stay");
    let rows = v.backup(&[]);
    assert_eq!(rows[0]["files"].as_i64(), Some(0), "not copied again: {rows:?}");
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn attachments_of_every_chat_with_filters_and_totals() {
    // spec 010 US1-US3: no chat (newest first), the type, found and missing, totals, orphans, a plain copy
    let v = with_files();
    fs::write(v.profile.join("ViberDownloads").join("stray.txt"), "no message").unwrap();
    let all = v.live(&["--format", "json", "attachments"]);
    let tokens = |r: &[Value]| -> Vec<i64> { r.iter().filter_map(|a| a["token"].as_i64()).collect() };
    assert_eq!(tokens(&all), [2003, 2002, 2001, 2000], "newest first");
    let report = &all[3];
    assert_eq!((report["chat_id"].as_i64(), report["chat"].as_str()), (Some(10), Some("Alice")), "{report}");
    assert_eq!((report["file_size"].as_i64(), report["disk_size"].as_i64()), (Some(10), Some(10)), "{report}");
    assert_eq!(tokens(&v.live(&["--format", "json", "attachments", "--type", "photo"])), [2001]);
    let found = tokens(&v.live(&["--format", "json", "attachments", "--found"]));
    let missing = tokens(&v.live(&["--format", "json", "attachments", "--missing"]));
    assert!(missing.contains(&2002) && !found.contains(&2002), "{found:?} {missing:?}");
    assert_eq!(found.len() + missing.len(), 4, "every attachment is found or missing");

    let rows = v.live(&["--format", "json", "attachments", "--summary"]);
    let total = rows.last().unwrap();
    assert_eq!((total["row"].as_str(), total["files"].as_i64()), (Some("total"), Some(4)), "{rows:?}");
    assert_eq!(total["missing"].as_i64(), Some(i64::try_from(missing.len()).unwrap()), "{total}");
    let by_chat = v.live(&["--format", "json", "attachments", "--summary", "--by", "chat"]);
    assert_eq!((by_chat[0]["chat_id"].as_i64(), by_chat[0]["chat"].as_str()), (Some(10), Some("Alice")));
}

#[test]
fn attachments_orphans_a_plain_copy_and_copies_by_chat() {
    let mut v = with_files();
    let downloads = v.profile.join("ViberDownloads");
    fs::write(downloads.join("stray.txt"), "no message").unwrap();
    // a thumbnail kept in the downloads folder belongs to its message, it is no orphan
    fs::write(downloads.join("thumb-2.jpg"), "small").unwrap();
    let thumb = downloads.join("thumb-2.jpg").to_str().unwrap().replace('\'', "''");
    v.writes(&format!(
        "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                            PayloadPath, ThumbnailPath) values
            (14, 1765000540000, 0, 10, 2, 2004, 3, '', '{{}}', '/nowhere/gone.mp4', '{thumb}')"
    ));

    let orphans: Vec<String> = v
        .live(&["--format", "json", "attachments", "--orphans"])
        .iter()
        .filter(|a| a["status"] == "orphan")
        .map(|a| a["file_name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(orphans, ["stray.txt"], "only the file no message refers to");

    // a plain copy: the files are not looked for
    let plain = v.dir.path().join("plain-copy.db");
    assert_eq!(v.run(&["decrypt", "-o", plain.to_str().unwrap()]).0, 0);
    let (rc, out, err) =
        v.bare(&["--plain", plain.to_str().unwrap(), "--account", PHONE, "--format", "json", "attachments"]);
    assert_eq!(rc, 0, "{err}");
    assert!(out.lines().all(|l| l.contains("\"status\":\"no_profile\"")), "{out}");

    // --copy-to without a chat: a directory per chat, private files
    let to = v.dir.path().join("copies");
    let copied = v.live(&["--format", "json", "attachments", "--found", "--copy-to", to.to_str().unwrap()]);
    let path = copied[0]["copied_to"].as_str().unwrap().to_string();
    assert!(path.replace('\\', "/").contains("/copies/10/2025-12/"), "{path}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let inside = v.profile.join("out");
    let (rc, _, err) = v.run(&["attachments", "--copy-to", inside.to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("inside the Viber profile"), "{err}");
}

#[test]
fn contacts_into_vcard_and_csv() {
    // spec 006: the address book as vCard and CSV, private, never inside the profile, photos with --photos
    let v = with_files();
    let listed = v.live(&["--format", "json", "contacts"]);
    let alice = listed.iter().find(|c| c["name"] == "Alice").unwrap();
    assert_eq!((alice["client_name"].as_str(), alice["in_address_book"].as_bool()), (Some(""), Some(true)), "{alice}");
    assert_eq!(alice["birthday"].as_str(), Some(""));
    let names = |args: &[&str]| -> Vec<String> {
        v.live(&[&["--format", "json", "contacts"], args].concat())
            .iter()
            .map(|c| c["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&["--chat", "Family"]), ["Alice", "Bob"]);
    assert_eq!(names(&["--with-messages"]), ["Alice", "Bob"], "Alice in a direct chat, Bob wrote in the group");

    let vcf = v.dir.path().join("book.vcf");
    let summary = v.live(&["--format", "json", "contacts", "-o", vcf.to_str().unwrap(), "--photos"]);
    let s = &summary[0];
    assert_eq!(
        (s["format"].as_str(), s["contacts"].as_i64(), s["no_photo"].as_i64()),
        (Some("vcard"), Some(2), Some(1)),
        "{s}"
    );
    let text = fs::read_to_string(&vcf).unwrap();
    assert_eq!(text.matches("BEGIN:VCARD\r\n").count(), 2);
    assert!(text.contains("TEL;TYPE=CELL:+375000000002\r\n") && text.contains("CATEGORIES:Viber\r\n"), "{text}");
    assert!(text.contains("PHOTO;ENCODING=b;TYPE=JPEG:"), "the photo of Alice");
    assert!(!text.contains("+375000000001"), "not the owner");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&vcf).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let uids = |t: &str| t.lines().filter(|l| l.starts_with("UID:")).map(str::to_string).collect::<Vec<_>>();
    v.live(&["--format", "json", "contacts", "-o", vcf.to_str().unwrap()]);
    assert_eq!(uids(&fs::read_to_string(&vcf).unwrap()), uids(&text), "the same cards between runs");
}

#[test]
fn contacts_csv_and_the_refusals() {
    let v = with_files();
    let csv = v.dir.path().join("book.csv");
    v.live(&["--format", "json", "contacts", "-o", csv.to_str().unwrap()]);
    let table = fs::read_to_string(&csv).unwrap();
    assert!(table.starts_with("\u{feff}id;name;client_name;phone;birthday;in_address_book\r\n"), "{table}");
    assert_eq!(table.lines().count(), 3);

    let other = v.dir.path().join("notes.vcf");
    fs::write(&other, "my notes").unwrap();
    for (args, why) in
        [(vec!["contacts", "-o", "-"], "not stdout"), (vec!["contacts", "-o", other.to_str().unwrap()], "pass --force")]
    {
        let (rc, _, err) = v.run(&args);
        assert_eq!(rc, 1, "{args:?}");
        assert!(err.contains(why), "{err}");
    }
    let inside = v.profile.join("book.vcf");
    let (rc, _, err) = v.run(&["contacts", "-o", inside.to_str().unwrap(), "--force"]);
    assert_eq!(rc, 1);
    assert!(err.contains("inside the Viber profile"), "{err}");
    assert_eq!(v.run(&["contacts", "-o", other.to_str().unwrap(), "--force"]).0, 0);
}

#[test]
fn members_of_a_group_and_their_history() {
    // spec 008: the owner is the admin of Family; Alice added Bob, then left; a backup copy notices Bob leave
    let v = Viber::with_history(&format!(
        "{HISTORY}
         insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body) values
             (8, 1765000100000, 0, 20, 2, 1108, 66, 'mid-bob'),
             (9, 1765000200000, 0, 20, 2, 1109, 77, 'mid-alice');"
    ));
    let rows = v.live(&["--format", "json", "members", "Family"]);
    let got: Vec<(String, String, i64, bool)> = rows
        .iter()
        .map(|r| {
            (
                r["name"].as_str().unwrap().to_string(),
                r["role"].as_str().unwrap().to_string(),
                r["messages"].as_i64().unwrap(),
                r["me"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("Me".to_string(), "admin".to_string(), 0, true),
            ("Alice".into(), "member".into(), 2, false),
            ("Bob".into(), "member".into(), 1, false)
        ],
        "admins first, then by name; her service messages count, as messages shows them"
    );
    assert_eq!(v.live(&["--format", "json", "members", "Family", "--role", "admin"]).len(), 1);
    let history: Vec<(String, String, String)> = v
        .live(&["--format", "json", "members", "Family", "--history"])
        .iter()
        .map(|e| {
            (e["action"].as_str().unwrap().into(), e["name"].as_str().unwrap().into(), e["by"].as_str().unwrap().into())
        })
        .collect();
    assert_eq!(
        history,
        [
            ("joined".to_string(), "Bob".to_string(), "Alice".to_string()),
            ("left".into(), "Alice".into(), "Alice".into())
        ]
    );
    let chats: Vec<(i64, String)> = v
        .live(&["--format", "json", "chats", "--member", "Bob"])
        .iter()
        .map(|c| (c["id"].as_i64().unwrap(), c["role"].as_str().unwrap().to_string()))
        .collect();
    assert_eq!(chats, [(20, "member".to_string())]);
}

#[test]
fn a_backup_copy_keeps_who_left() {
    // spec 008 FR-013, FR-014: a backup copy notices Bob leave Family and keeps him
    let mut v = Viber::new();
    v.backup(&[]);
    v.writes("delete from ChatRelation where ChatID = 20 and ContactID = 3;");
    v.backup(&[]);
    let all = v.on_copy(&["--format", "json", "members", "Family", "--all"]);
    let bob = all.iter().find(|r| r["name"] == "Bob").unwrap();
    assert_eq!((bob["is_member"].as_bool(), bob["role"].as_str()), (Some(false), Some("former")), "{bob}");
    assert!(bob["left_noticed"].as_str().is_some_and(|t| !t.is_empty()), "{bob}");
    assert!(
        v.on_copy(&["--format", "json", "members", "Family"]).iter().all(|r| r["name"] != "Bob"),
        "only with --all"
    );
    let noticed: Vec<(String, bool)> = v
        .on_copy(&["--format", "json", "members", "Family", "--history"])
        .iter()
        .map(|e| (e["action"].as_str().unwrap().to_string(), e["noticed"].as_bool().unwrap()))
        .collect();
    assert_eq!(noticed.last(), Some(&("left".to_string(), true)), "{noticed:?}");
}

#[test]
fn diff_shows_what_changed_since_the_backup() {
    // spec 012 US1: after the backup a message comes, one is edited, one deleted for everyone, one for me
    let mut v = Viber::new();
    v.backup(&[]);
    v.writes(&format!(
        "{NEW_MESSAGE};
         update Events set Body = 'hi, edited' where Token = 1001;
         update Events set MessageType = 72, Body = null where Token = 1002;
         delete from Events where Token = 1003;"
    ));
    let dir = v.backup_dir();
    let rows = v.live(&["--format", "json", "diff", dir.to_str().unwrap()]);
    let got: Vec<(String, i64, String)> = rows
        .iter()
        .map(|r| {
            let scope = r.get("deleted_for").and_then(Value::as_str).unwrap_or("-");
            (r["event"].as_str().unwrap().to_string(), r["token"].as_i64().unwrap(), scope.to_string())
        })
        .collect();
    assert_eq!(
        got,
        [
            ("edited".to_string(), 1001, "-".to_string()),
            ("deleted".into(), 1002, "everyone".into()),
            ("deleted".into(), 1003, "me".into()),
            ("message".into(), 1004, "-".into())
        ],
        "{rows:?}"
    );
    assert_eq!((rows[0]["old_text"].as_str(), rows[0]["text"].as_str()), (Some("hi"), Some("hi, edited")));
    assert_eq!(rows[1]["text"].as_str(), Some("ПРИВЕТ всем"), "the content the backup kept");
    let total = v.live(&["--format", "json", "diff", dir.to_str().unwrap(), "--summary"]).pop().unwrap();
    let counts: Vec<i64> = ["messages", "edited", "deleted", "deleted_everyone", "deleted_me"]
        .iter()
        .map(|k| total[*k].as_i64().unwrap())
        .collect();
    assert_eq!(counts, [1, 1, 2, 1, 1], "{total}");
    // the sources are arguments
    let (rc, _, err) = v.run(&["--backup", dir.to_str().unwrap(), "diff", dir.to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("diff takes its sources as arguments"), "{err}");
    // two sources: the copy against itself
    assert!(v.live(&["--format", "json", "diff", dir.to_str().unwrap(), dir.to_str().unwrap()]).is_empty());
}

#[test]
fn restore_makes_a_database_for_viber_and_changes_nothing_else() {
    let mut v = Viber::new();
    v.backup(&[]);
    // Viber was installed anew: only the last message is there, under other ids
    v.replace(&HISTORY.replace(
        "(1, 1765000000000, 0, 10, 2, 1000, 1, 'Привет', null, '', ''),
        (2, 1765000060000, 0, 10, 2, 1001, 1, 'hi', null, '', ''),
        (3, 1765000120000, 1, 10, 1, 1002,",
        "(1, 1765000120000, 1, 10, 1, 1002,",
    ));
    let (profile, copy) = (snapshot(&v.profile), snapshot(&v.backup_dir()));
    let dir = v.backup_dir();
    let dir = dir.to_str().unwrap();
    let out = v.dir.path().join("for-viber.db");
    let out_text = out.to_str().unwrap();
    let restore = |more: &[&str]| v.run(&[&["--backup", dir, "--format", "json", "restore"], more].concat());
    let counts = |text: &str| -> BTreeMap<String, i64> {
        let rows = text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap());
        rows.map(|r| (r["what"].as_str().unwrap().to_string(), r["count"].as_i64().unwrap())).collect()
    };

    let (rc, dry, err) = restore(&["--dry-run", "-o", out_text]);
    assert_eq!((rc, counts(&dry)["messages"]), (0, 2), "{err}");
    assert!(err.contains("no file was written") && !out.exists(), "{err}");
    let (rc, text, err) = restore(&["-o", out_text]);
    assert_eq!((rc, &text), (0, &dry), "{err}");
    assert!(err.contains("Quit Viber") && err.contains(out_text) && err.contains("To go back"), "{err}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&out).unwrap().permissions().mode() & 0o777, 0o600);
    }
    let texts = |args: &[&str]| -> Vec<String> {
        let rows = v.live(&[args, &["--format", "json", "messages", "10"]].concat());
        rows.iter().map(|r| r["text"].as_str().unwrap().to_string()).collect()
    };
    let (rc, plain, err) = v.bare(&["--plain", out_text, "--format", "json", "messages", "10"]);
    assert_eq!((rc, plain.lines().count()), (0, 3), "{err}");

    // refused, and nothing appears
    let (rc, _, err) = restore(&["-o", out_text]);
    assert!(rc == 1 && err.contains("exists already"), "{err}");
    let inside = v.profile.join(PHONE).join("new.db");
    let (rc, _, err) = restore(&["-o", inside.to_str().unwrap()]);
    assert!(rc == 1 && err.contains("inside the Viber profile"), "{err}");
    let (rc, _, err) = restore(&["-o", v.backup_dir().join("new.db").to_str().unwrap()]);
    assert!(rc == 1 && err.contains("inside the backup copy"), "{err}");
    let (rc, _, err) = v.run(&["restore", "-o", v.dir.path().join("x.db").to_str().unwrap()]);
    assert!(rc == 1 && err.contains("--backup DIR restore"), "{err}");
    let (rc, _, err) = restore(&["--chat", "Nobody", "--dry-run"]);
    assert_eq!(rc, 1, "{err}");
    assert_eq!((snapshot(&v.profile), snapshot(&v.backup_dir())), (profile, copy));

    // in place, as the steps say: the history is whole and a second run adds nothing
    let account = v.profile.join(PHONE);
    let _ = fs::remove_file(account.join("viber.db-wal"));
    let _ = fs::remove_file(account.join("viber.db-shm"));
    fs::copy(&out, account.join("viber.db")).unwrap();
    assert_eq!(texts(&[]), ["Привет", "hi", "ПРИВЕТ всем"]);
    let (rc, text, err) = restore(&["--dry-run"]);
    assert_eq!((rc, counts(&text)["messages"]), (0, 0), "{err}");
}

#[test]
fn a_database_of_an_unknown_schema_is_kept_once_a_day() {
    let mut v = Viber::new();
    v.backup(&[]);
    v.replace(&HISTORY.replace("'83.0.0.0'", "'90.0.0.0'"));
    let dir = v.backup_dir();
    v.run(&["backup", dir.to_str().unwrap()]);
    let first = v.manifest()["accounts"][0]["unsupported"][0]["path"].as_str().unwrap().to_string();
    // the names have seconds; near midnight the two are of different days and both stay
    std::thread::sleep(std::time::Duration::from_millis(1100));
    v.writes(NEW_MESSAGE);
    v.run(&["backup", dir.to_str().unwrap()]);
    let m = v.manifest();
    let kept = m["accounts"][0]["unsupported"].as_array().unwrap();
    let day = |i: usize| kept[i]["time"].as_str().unwrap()[..10].to_string();
    assert!(kept.len() == 1 || day(0) != day(1), "{kept:?}");
    assert_eq!(dir.join(&first).exists(), kept.len() == 2, "the earlier one of the day is removed");
    assert_eq!(check(&v, false), (0, vec![]));

    // forget cannot look into it: it says so and does not end as if all was done
    let (rc, rows, err) = forget(&v, &["--message", "1001"]);
    assert_eq!((rc, removed(&rows, "history")), (1, 1), "{err}");
    assert!(err.contains("nothing was forgotten in it") && err.contains("unsupported"), "{err}");
}

/// A reply to the message 1010 and a pin of it.
const QUOTED: &str = r#"
    insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info) values
        (7, 1765000400000, 0, 10, 2, 1010, 1, 'MARKER-quoted-0b1e', null),
        (8, 1765000500000, 1, 10, 1, 1011, 1, 'an answer',
         '{"quote": {"token": 1010, "text": "MARKER-quoted-0b1e", "memberID": "mid-alice"}}'),
        (9, 1765000600000, 1, 10, 1, 1012, 15, 'MARKER-quoted-0b1e',
         '{"pin": {"token": 1010, "text": "MARKER-quoted-0b1e", "action": "create"}}');"#;

#[test]
fn forget_takes_the_text_out_of_replies_and_pins() {
    // spec 020 SC-002: the reply and the pin stay, without the words of the forgotten message
    let v = Viber::with_history(&format!("{HISTORY}{QUOTED}"));
    v.backup(&[]);
    let exp = v.dir.path().join("exp");
    let (rc, _, err) = v.run(&["export", "Alice", "-o", exp.to_str().unwrap()]);
    assert_eq!(rc, 0, "{err}");
    let (rc, rows, err) = forget(&v, &["--message", "1010", "--export", exp.to_str().unwrap()]);
    assert_eq!((rc, removed(&rows, "history")), (0, 1), "{err}");
    assert!(err.contains("the text left 2 replies and pins"), "{err}");
    for dir in [&v.backup_dir(), &exp] {
        assert_eq!(files_holding(dir, "MARKER-quoted-0b1e"), Vec::<PathBuf>::new(), "no byte of it is left");
    }
    let reply = v.on_copy(&["--format", "json", "messages", "Alice"]).into_iter().find(|m| m["token"] == 1011).unwrap();
    assert_eq!((reply["text"].as_str(), reply["reply_to"].as_i64()), (Some("an answer"), Some(1010)));
    assert!(reply["reply_text"].is_null(), "{reply}");
    assert_eq!(check(&v, false), (0, vec![]));
}

#[test]
fn forget_is_finished_by_another_run() {
    // the message is only in the older history: the manifest follows the file it rewrites
    let mut v = Viber::with_history(&format!(
        "{HISTORY_69}
         insert into Events values (7, 1765000400000, 0, 0, 10, 2, 1010);
         insert into Messages values (7, 1, 'MARKER-older-3c', null, '', '', null);"
    ));
    v.backup(&[]);
    v.config("[backup]\nkeep_own_deletions = \"none\"\n");
    v.replace(HISTORY);
    v.backup(&[]);
    let held = files_holding(&v.backup_dir(), "MARKER-older-3c");
    assert_eq!(held.len(), 1, "only the older history: {held:?}");
    let (rc, _, err) = forget(&v, &["--message", "1010"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(files_holding(&v.backup_dir(), "MARKER-older-3c"), Vec::<PathBuf>::new());
    assert_eq!(check(&v, false), (0, vec![]));
}

#[cfg(unix)]
#[test]
fn forget_says_which_file_it_could_not_remove() {
    use std::os::unix::fs::PermissionsExt;
    let v = with_files();
    v.backup(&[]);
    let files = v.backup_dir().join(PHONE).join("files").join("2025-12");
    fs::set_permissions(&files, fs::Permissions::from_mode(0o500)).unwrap();
    let (rc, _, err) = forget(&v, &["--message", "2001"]);
    fs::set_permissions(&files, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(rc, 1, "{err}");
    assert!(err.contains("it stays: delete it"), "{err}");
    assert_eq!(check(&v, true).0, 0);
    assert_eq!(files_holding(&v.backup_dir(), "a photo"), Vec::<PathBuf>::new());
}

#[test]
fn repair_keeps_a_history_the_manifest_does_not_name() {
    // an older manifest came back (a sync tool): the only history there is must not be removed as extra
    let v = Viber::new();
    v.backup(&[]);
    let other = v.history().with_file_name("history-7.db");
    fs::rename(v.history(), &other).unwrap();
    let (rc, lines) = check(&v, true);
    assert_eq!(rc, 1);
    assert!(other.is_file() && lines.iter().any(|l| l.contains("may be the missing history")), "{lines:?}");
}
