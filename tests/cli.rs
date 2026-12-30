//! The command line as a whole: the built binary on a small plain database and on a synthetic Viber
//! profile with an encrypted viber.db (no Viber needed).

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[allow(dead_code, reason = "only the key of a machine id")]
#[path = "../src/store/keys.rs"]
mod keys;
#[path = "support/sample.rs"]
mod sample;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// Contacts 1 (owner) and 2 (Alice), direct chat 10, three incoming messages (the 29.x layout).
const HISTORY: &str = "create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
         create table ChatRelation(ChatID INT, ContactID INT);
         create table ChatInfo(ChatID INT, Name TEXT);
         create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                             MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
         insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002');
         insert into ChatRelation values (10, 1), (10, 2);
         insert into ChatInfo values (10, '');
         insert into Events values (1, 1765000000000, 0, 10, 2, 1000, 1, 'Привет', null, '', ''),
                                   (2, 1765000060000, 0, 10, 2, 1001, 1, 'hi', null, '', ''),
                                   (3, 1765000120000, 1, 10, 1, 1002, 1, 'ПРИВЕТ всем', null, '', '');";

fn plain_db(dir: &Path) -> PathBuf {
    let path = dir.join("plain.db");
    rusqlite::Connection::open(&path).unwrap().execute_batch(HISTORY).unwrap();
    path
}

fn viberdb(args: &[&str]) -> (i32, String, String) {
    let r = Command::new(BIN).args(args).output().unwrap();
    (r.status.code().unwrap_or(-1), String::from_utf8(r.stdout).unwrap(), String::from_utf8(r.stderr).unwrap())
}

#[test]
fn version() {
    assert_eq!(viberdb(&["--version"]).1.trim(), env!("CARGO_PKG_VERSION"));
}

#[test]
fn info_with_plain_copy_needs_no_profile() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let (rc, out, err) =
        viberdb(&["--plain", db.to_str().unwrap(), "--profile", "/nonexistent", "--format", "json", "info"]);
    assert_eq!(rc, 0, "{err}");
    let info: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!((info["events"].as_i64(), info["chats"].as_i64()), (Some(3), Some(1)));
    assert!(info.get("error").is_none());
}

/// The schema of `info`: a number for `N.0.0.0`, the string of the string schema of Viber 13.9 (spec 014
/// FR-008), and whether the documentation describes it.
#[test]
fn info_shows_the_schema_as_viber_wrote_it() {
    for (versions, shown, described) in [
        ("create table Versions(VersionNumber TEXT, TimeStamp INT); insert into Versions values ('69.0.0.0', 0)",
         serde_json::json!(69), true),
        ("create table Versions(VersionID INTEGER PRIMARY KEY, VersionNumber TEXT, TimeStamp INT, Status INT, Title TEXT);
          insert into Versions(VersionNumber, TimeStamp, Status, Title) values ('13.9.0.2', 0, 3, 'Default version')",
         serde_json::json!("13.9.0.2"), true),
        ("create table Versions(VersionNumber TEXT, TimeStamp INT); insert into Versions values ('46.0.0.0', 0)",
         serde_json::json!(46), false),
    ] {
        let d = tempfile::tempdir().unwrap();
        let db = plain_db(d.path());
        rusqlite::Connection::open(&db).unwrap().execute_batch(versions).unwrap();
        let (rc, out, err) = viberdb(&["--plain", db.to_str().unwrap(), "--format", "json", "info"]);
        assert_eq!(rc, 0, "{err}");
        let info: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!((&info["schema_version"], info["schema_described"].as_bool()), (&shown, Some(described)));
    }
}

#[test]
fn search_and_messages_as_json_lines() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let (rc, out, _) = viberdb(&["--plain", plain, "--format", "json", "search", "привет"]);
    assert_eq!(rc, 0);
    let texts: Vec<String> =
        out.lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()["text"].to_string()).collect();
    assert_eq!(texts, ["\"ПРИВЕТ всем\"", "\"Привет\""]);
    let (rc, out, _) = viberdb(&["--plain", plain, "--format", "tsv", "messages", "Alice", "--last", "2"]);
    assert_eq!(rc, 0);
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].starts_with("time\tts\tchat_id\tchat\toutgoing\tsender"));
    assert_eq!(lines.len(), 3);
    assert!(lines[2].contains("\ttrue\tme\t"));
}

#[test]
fn closed_pipe_is_not_an_error() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let many = "with recursive n(i) as (select 1 union all select i + 1 from n limit 300000) select i from n";
    let mut child = Command::new(BIN)
        .args(["--plain", db.to_str().unwrap(), "sql", many])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut first).unwrap(); // reader dropped: `| head -1`
    let mut err = String::new();
    child.stderr.take().unwrap().read_to_string(&mut err).unwrap();
    assert_eq!((child.wait().unwrap().code(), err.as_str()), (Some(0), ""));
}

/// A backup copy numbers the chats and contacts the profile lacks below zero: such an id is a chat or a
/// contact, not an unknown flag.
#[test]
fn a_negative_id_names_a_chat_or_a_contact() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "insert into Contact values (-5, 'Bob', '', '+375000000005');
             insert into ChatRelation values (-72, 1), (-72, -5);
             insert into ChatInfo values (-72, '');
             insert into Events values (4, 1765000180000, 0, -72, -5, 1003, 1, 'from the old copy', null, '', '');",
        )
        .unwrap();
    let plain = db.to_str().unwrap();
    let texts = |args: &[&str]| {
        let (rc, out, err) = viberdb(&[&["--plain", plain, "--format", "json"], args].concat());
        assert_eq!((rc, err.as_str()), (0, ""), "{args:?}");
        out.lines().filter(|l| l.contains("from the old copy")).count()
    };
    assert_eq!(texts(&["messages", "-72"]), 1);
    assert_eq!(texts(&["search", "--chat", "-72", "old"]), 1);
    assert_eq!(texts(&["search", "--from", "-5", "old"]), 1);
    let (rc, _, err) = viberdb(&["--plain", plain, "messages", "-x"]);
    assert_eq!(rc, 1, "{err}");
}

/// Spec 022 FR-006: `chats --preview` adds the beginning of the last message; without it the records stay.
#[test]
fn chats_preview_the_last_message() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let (rc, out, _) = viberdb(&["--plain", plain, "--format", "json", "chats", "--preview"]);
    let chat: serde_json::Value = serde_json::from_str(out.lines().next().unwrap()).unwrap();
    assert_eq!((rc, chat["preview"].as_str(), chat["preview_type"].as_str()), (0, Some("ПРИВЕТ всем"), Some("text")));
    let (_, out, _) = viberdb(&["--plain", plain, "--format", "json", "chats"]);
    assert!(!out.contains("preview"), "{out}");
}

#[test]
fn errors_go_to_stderr_with_exit_code() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let (rc, out, err) = viberdb(&["--plain", plain, "messages", "nobody"]);
    assert_eq!((rc, out.as_str(), err.as_str()), (1, "", "viberdb: no chat matches 'nobody'; see `viberdb chats`\n"));
    // spec 010: attachments of a plain copy are listed with the status no_profile (files are not looked for)
    let (rc, _, err) = viberdb(&["--plain", plain, "attachments", "10"]);
    assert_eq!((rc, err.as_str()), (0, "files 0, thumbnails only 0, missing 0\n"), "{err}");
    assert_eq!(
        viberdb(&["--plain", plain, "sql", "delete from Events"]).2,
        "viberdb: sql only reads: this statement would write or change the connection\n"
    );
}

#[test]
fn plain_copy_owner_from_account() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let name = |args: &[&str]| {
        let (rc, out, err) = viberdb(&[&["--plain", plain, "--format", "json"], args, &["chats"]].concat());
        assert_eq!(rc, 0, "{err}");
        serde_json::from_str::<serde_json::Value>(out.lines().next().unwrap()).unwrap()["name"].to_string()
    };
    assert_eq!(name(&[]), "\"Alice\""); // contact 1 is the owner by default
    assert_eq!(name(&["--account", "+375000000002"]), "\"Me\""); // Alice's copy: the other person is Me
}

#[test]
fn key_must_be_hex() {
    for bad in ["zz", "abc", "61'; drop"] {
        let (rc, _, err) = viberdb(&["--profile", "/nonexistent", "--key", bad, "decrypt"]);
        assert_eq!(rc, 1);
        assert_eq!(err, "viberdb: --key must be a hex string with an even number of digits\n");
    }
}

#[test]
fn sql_only_reads() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let leak = d.path().join("leak.db");
    let other = d.path().join("other.db");
    for q in [
        format!("vacuum into '{}'", leak.display()),
        format!("attach '{}' as x", other.display()),
        "create temp table t(x)".to_string(),
        "insert into Events(EventID) values (9)".to_string(),
        "pragma query_only = 0".to_string(),
        "pragma user_version = 5".to_string(),
        "vacuum".to_string(),
        "select load_extension('x')".to_string(),
    ] {
        let (rc, _, err) = viberdb(&["--plain", plain, "sql", &q]);
        assert_eq!(rc, 1, "{q}: {err}");
    }
    assert!(!leak.exists() && !other.exists(), "no file is written");
    for q in
        ["select count(*) from Events", "pragma table_info(Events)", "pragma user_version", "pragma integrity_check"]
    {
        let (rc, _, err) = viberdb(&["--plain", plain, "sql", q]);
        assert_eq!(rc, 0, "{q}: {err}");
    }
}

// --- a synthetic Viber profile: config.db, an encrypted viber.db and its WAL -------------------------

const PHONE: &str = "375000000001";
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";
const TIMESTAMP: &str = "1700000000";
/// The account tables `info` reads: schema 83, the Viber that wrote last.
const VERSIONS: &str = "create table Versions(VersionNumber TEXT, TimeStamp INT);
    insert into Versions values ('69.0.0.0', 1), ('83.0.0.0', 2);
    create table Settings(Title TEXT, Value TEXT);
    insert into Settings values ('ViberVersion', '29.7.0.4');";

struct Viber {
    dir: tempfile::TempDir,
    profile: PathBuf,
    plain: PathBuf,
    key: [u8; 16],
    enc_db: Vec<u8>,
    wal: Option<sample::WalWriter>,
}

impl Viber {
    /// The profile; `copy`: with the machine id of its machine in <profile>/machine-id.
    fn new(copy: bool) -> Viber {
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
        if copy {
            fs::write(profile.join("machine-id"), format!("{MACHINE_ID}\n")).unwrap();
        }
        let plain = dir.path().join("plain.db");
        sample::plain_db(&plain, 4096, &format!("{HISTORY}\n{VERSIONS}"));
        let key = sample::key_of_hexkey(&keys::machine_id_key(MACHINE_ID, TIMESTAMP));
        let enc_db = sample::encrypt_db_with(&key, &fs::read(&plain).unwrap());
        let v = Viber { dir, profile, plain, key, enc_db, wal: None };
        v.write_live();
        v
    }

    fn db(&self) -> PathBuf {
        self.profile.join(PHONE).join("viber.db")
    }

    fn cache(&self) -> PathBuf {
        self.dir.path().join("cache")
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

    /// viberdb on this profile, its cache in a directory of the test.
    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let r = Command::new(BIN)
            .arg("--profile")
            .arg(&self.profile)
            .args(args)
            .env("XDG_CACHE_HOME", self.cache())
            .env_remove("VIBERDB_MAX_AGE")
            .output()
            .unwrap();
        let (out, err) = (String::from_utf8(r.stdout).unwrap(), String::from_utf8(r.stderr).unwrap());
        let hexkey = keys::machine_id_key(MACHINE_ID, TIMESTAMP);
        assert!(!out.contains(&hexkey) && !err.contains(&hexkey), "the key is never printed");
        (r.status.code().unwrap_or(-1), out, err)
    }

    fn json(&self, args: &[&str]) -> Vec<serde_json::Value> {
        let (rc, out, err) = self.run(&[&["--format", "json"], args].concat());
        assert_eq!(rc, 0, "{err}");
        out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
    }

    fn info(&self) -> serde_json::Value {
        let (rc, out, err) = self.run(&["--format", "json", "info"]);
        assert_eq!(rc, 0, "{err}");
        serde_json::from_str(&out).unwrap()
    }

    fn texts(&self, chat: &str) -> Vec<String> {
        self.json(&["messages", chat]).iter().map(|m| m["text"].as_str().unwrap_or("").to_string()).collect()
    }

    /// The files of the profile with their contents: viberdb never changes them.
    fn profile_files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut out = Vec::new();
        let mut dirs = vec![self.profile.clone()];
        while let Some(d) = dirs.pop() {
            for e in fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                } else {
                    out.push((p.clone(), fs::read(&p).unwrap()));
                }
            }
        }
        out.sort();
        out
    }
}

const NEW_MESSAGE: &str = "insert into Events values (4, 1765000180000, 0, 10, 2, 1003, 1, 'новое', null, '', '')";

#[test]
fn history_without_viber() {
    let v = Viber::new(true);
    let before = v.profile_files();
    let chats = v.json(&["chats"]);
    assert_eq!((chats.len(), chats[0]["name"].as_str()), (1, Some("Alice")));
    assert_eq!(v.texts("Alice"), ["Привет", "hi", "ПРИВЕТ всем"]);
    let found: Vec<_> = v.json(&["search", "привет"]).iter().map(|m| m["text"].to_string()).collect();
    assert_eq!(found, ["\"ПРИВЕТ всем\"", "\"Привет\""]);
    info_of_a_fresh_cache(&v);
    assert_eq!(before, v.profile_files(), "the profile is not changed, nothing is created in it");
}

/// `info` after the first run: the key scheme, the cache and its sync, the schema; the cache is private.
fn info_of_a_fresh_cache(v: &Viber) {
    let info = v.info();
    assert_eq!(info["key_scheme"], "machine-id");
    assert_eq!((info["sync"].as_str(), info["cached"].as_bool()), (Some("current"), Some(true)));
    assert_eq!((info["events"].as_i64(), info["account"].as_str()), (Some(3), Some(PHONE)));
    assert_eq!((info["schema_version"].as_i64(), info["schema_described"].as_bool()), (Some(83), Some(true)));
    assert_eq!(info["viber_version"], "29.7.0.4");
    let cache = v.cache().join("viberdb").join(format!("{PHONE}.db"));
    assert_eq!(info["cache"].as_str(), Some(cache.to_str().unwrap()));
    assert!(info["synced"].as_str().is_some_and(|s| s.len() == 19), "{info}");
    for gone in ["viber_dir", "viber_found", "viber_downloaded", "unsee", "error"] {
        assert!(info.get(gone).is_none(), "{gone}: {info}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&v.cache().join("viberdb")), 0o700);
        assert_eq!(mode(&cache), 0o600);
    }
}

#[test]
fn a_new_message_between_two_runs() {
    let mut v = Viber::new(true);
    assert_eq!(v.texts("Alice").len(), 3);
    v.writes(NEW_MESSAGE);
    let info = v.info();
    let report = &info["sync_report"];
    assert_eq!((info["sync"].as_str(), report["rebuilt"].as_bool()), (Some("fresh"), Some(false)), "{info}");
    let pages = report["pages"].as_i64().unwrap();
    let written = report["rewritten"].as_i64().unwrap() + report["added"].as_i64().unwrap();
    assert!((1..=3).contains(&written) && written < pages, "{report}");
    assert_eq!(v.texts("Alice").last().map(String::as_str), Some("новое"));

    // Viber checkpoints: the same pages, nothing to write
    v.enc_db = v.wal.take().unwrap().checkpoint(&v.enc_db);
    v.write_live();
    assert_eq!(v.info()["sync"], "current");
    // --refresh builds the cache anew
    let (rc, _, err) = v.run(&["--refresh", "chats"]);
    assert_eq!(rc, 0, "{err}");
    assert_eq!(v.texts("Alice").len(), 4);
}

/// The previous cache answers, with a warning, while another viberdb keeps reading it: deterministic, unlike
/// a writer racing the reads (the cause "Viber kept writing" is tested in src/store/cache/ with hooks).
#[test]
fn the_previous_cache_answers_while_another_viberdb_reads_it() {
    let mut v = Viber::new(true);
    assert_eq!(v.texts("Alice").len(), 3);
    v.writes(NEW_MESSAGE);
    let cache = v.cache().join("viberdb").join(format!("{PHONE}.db"));
    let reader = rusqlite::Connection::open_with_flags(&cache, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    reader.execute_batch("BEGIN").unwrap();
    let n: i64 = reader.query_row("select count(*) from Events", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 3);
    let (rc, out, err) = v.run(&["--format", "json", "messages", "Alice"]);
    assert_eq!(rc, 0, "{err}");
    let head = "viberdb: another viberdb kept reading the cache; the data may lag behind (cache of ";
    assert!(err.starts_with(head), "{err}");
    assert_eq!(out.lines().count(), 3, "the previous cache, without the new message");
    reader.execute_batch("COMMIT").unwrap();
    drop(reader);
    let (rc, _, err) = v.run(&["chats"]);
    assert_eq!((rc, err.as_str()), (0, ""));
    assert_eq!(v.texts("Alice").len(), 4);
}

#[test]
fn a_copied_profile_with_its_machine_id() {
    let v = Viber::new(false);
    let ok = |args: &[&str]| {
        let (rc, _, err) = v.run(&[args, &["chats"]].concat());
        assert_eq!(rc, 0, "{args:?}: {err}");
    };
    ok(&["--machine-id", MACHINE_ID]);
    let file = v.dir.path().join("machine-id");
    fs::write(&file, MACHINE_ID).unwrap();
    ok(&["--machine-id", file.to_str().unwrap()]);
    fs::write(v.profile.join("machine-id"), MACHINE_ID).unwrap();
    ok(&[]);
    fs::remove_file(v.profile.join("machine-id")).unwrap();

    // without the id of its machine the key of this machine does not fit
    let (rc, out, err) = v.run(&["chats"]);
    assert_eq!((rc, out.as_str()), (1, ""));
    let head = format!("viberdb: no key opened {} (tried: machine-id, username", v.db().display());
    assert!(err.starts_with(&head), "{err}");
    assert!(err.contains("put the machine id of that machine") && err.contains("--machine-id"), "{err}");
}

#[test]
fn decrypt_writes_a_private_sqlite_file() {
    let v = Viber::new(true);
    let out_db = v.dir.path().join("history.db");
    let (rc, out, err) = v.run(&["decrypt", "-o", out_db.to_str().unwrap()]);
    assert_eq!((rc, out.trim(), err.trim()), (0, out_db.to_str().unwrap(), "key scheme: machine-id"));
    let con = rusqlite::Connection::open(&out_db).unwrap();
    let ok: String = con.query_row("pragma integrity_check", [], |r| r.get(0)).unwrap();
    let n: i64 = con.query_row("select count(*) from Events", [], |r| r.get(0)).unwrap();
    assert_eq!((ok.as_str(), n), ("ok", 3));
    drop(con);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&out_db).unwrap().permissions().mode() & 0o777, 0o600);
    }
    // without -o: the path of the synced cache
    let (rc, out, _) = v.run(&["decrypt"]);
    assert_eq!((rc, out.trim().ends_with(&format!("{PHONE}.db"))), (0, true));
    // an earlier copy is replaced
    assert_eq!(v.run(&["decrypt", "-o", out_db.to_str().unwrap()]).0, 0);
    let leftovers: Vec<_> = fs::read_dir(v.dir.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert!(leftovers.iter().all(|n| !n.to_string_lossy().ends_with(".part")), "{leftovers:?}");
}

#[test]
fn decrypt_refuses_the_profile_and_other_files() {
    let v = Viber::new(true);
    let before = v.profile_files();
    let inside = v.profile.join(PHONE).join("copy.db");
    let (rc, _, err) = v.run(&["decrypt", "--force", "-o", inside.to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("inside the Viber profile"), "{err}");
    assert_eq!(before, v.profile_files());

    let notes = v.dir.path().join("notes.txt");
    fs::write(&notes, "my notes").unwrap();
    let (rc, _, err) = v.run(&["decrypt", "-o", notes.to_str().unwrap()]);
    assert_eq!((rc, err.contains("--force")), (1, true), "{err}");
    assert_eq!(fs::read_to_string(&notes).unwrap(), "my notes");
    assert_eq!(v.run(&["decrypt", "--force", "-o", notes.to_str().unwrap()]).0, 0);
    assert!(fs::read(&notes).unwrap().starts_with(b"SQLite format 3\0"));
    let (rc, _, err) = v.run(&["decrypt", "-o", v.dir.path().to_str().unwrap()]);
    assert_eq!((rc, err.contains("is a directory")), (1, true), "{err}");
}

#[test]
fn removed_options_and_commands_are_errors_with_code_1() {
    let v = Viber::new(true);
    for args in [
        &["--viber-dir", "/opt/viber", "info"][..],
        &["--max-age", "5", "chats"],
        &["get-viber"],
        &["build-helper"],
        &[],
    ] {
        let (rc, out, err) = v.run(args);
        assert_eq!((rc, out.as_str()), (1, ""), "{args:?}");
        assert!(err.starts_with("error:"), "{args:?}: {err}");
    }
    let (rc, out, _) = v.run(&["--help"]);
    assert_eq!((rc, out.contains("Usage:")), (0, true));
}

#[test]
fn decrypt_removes_copies_of_killed_runs() {
    use std::time::{Duration, SystemTime};
    let v = Viber::new(true);
    let old = v.dir.path().join(".viberdb-killed.part");
    let young = v.dir.path().join(".viberdb-running.part");
    for p in [&old, &young] {
        fs::write(p, "half a history").unwrap();
    }
    let f = fs::File::options().write(true).open(&old).unwrap();
    f.set_modified(SystemTime::now() - Duration::from_secs(2 * 3600)).unwrap();
    drop(f);
    let out_db = v.dir.path().join("history.db");
    assert_eq!(v.run(&["decrypt", "-o", out_db.to_str().unwrap()]).0, 0);
    assert!(!old.exists(), "older than an hour: a killed run");
    assert!(young.exists(), "maybe another run that is still writing");
}

// --- following Viber (spec 013) ------------------------------------------------------------------------

/// A running viberdb (`watch`, `events --wait`) whose output lines arrive through channels.
struct Running {
    child: std::process::Child,
    out: std::sync::mpsc::Receiver<String>,
    err: std::sync::mpsc::Receiver<String>,
}

impl Running {
    /// The next line of stdout as JSON, or None after `secs`.
    fn next(&self, secs: u64) -> Option<serde_json::Value> {
        let line = self.out.recv_timeout(std::time::Duration::from_secs(secs)).ok()?;
        Some(serde_json::from_str(&line).unwrap())
    }

    /// Waits for a line of stderr that contains `needle`; the lines before it.
    fn stderr_until(&self, needle: &str, secs: u64) -> Vec<String> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        let mut seen = Vec::new();
        while let Ok(l) = self.err.recv_timeout(deadline.saturating_duration_since(std::time::Instant::now())) {
            let done = l.contains(needle);
            seen.push(l);
            if done {
                return seen;
            }
        }
        panic!("no '{needle}' on stderr within {secs} s: {seen:?}");
    }

    /// The exit code within `secs`.
    fn exit_code(&mut self, secs: u64) -> Option<i32> {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while std::time::Instant::now() < deadline {
            if let Some(s) = self.child.try_wait().unwrap() {
                return s.code();
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        None
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn lines_of(r: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(r).lines() {
            let Ok(l) = l else { break };
            if tx.send(l).is_err() {
                break;
            }
        }
    });
    rx
}

impl Viber {
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.arg("--profile").arg(&self.profile).args(args).env("XDG_CACHE_HOME", self.cache());
        c
    }

    fn spawn(&self, args: &[&str]) -> Running {
        let mut child =
            self.command(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        let out = lines_of(child.stdout.take().unwrap());
        let err = lines_of(child.stderr.take().unwrap());
        Running { child, out, err }
    }

    /// `watch --format json` that has started following.
    fn watch(&self, args: &[&str]) -> Running {
        let w = self.spawn(&[&["--format", "json", "watch", "--interval", "0.2"], args].concat());
        w.stderr_until("watching from cursor", 60);
        w
    }

    /// The records of `events --format json` (the cursor line apart) and the new cursor.
    fn events(&self, args: &[&str]) -> (Vec<serde_json::Value>, String) {
        let mut lines = self.json(&[&["events"], args].concat());
        let last = lines.pop().unwrap();
        assert_eq!(last["event"], "cursor", "{last}");
        (lines, last["cursor"].as_str().unwrap().to_string())
    }
}

/// Viber deletes message 1 for oneself and turns message 2 into code 72 (deleted for everyone).
const DELETE_TWO: &str = "delete from Events where EventID = 1;
    update Events set MessageType = 72, Body = null where EventID = 2;";

#[test]
#[allow(clippy::cognitive_complexity, reason = "one scenario checked step by step")]
fn events_after_a_cursor_report_deletions() {
    let mut v = Viber::new(true);
    let (none, start) = v.events(&[]);
    assert!(none.is_empty());
    assert_eq!(start, "3.0.1", "the end of the history; the first build is position 1 of the journal");
    v.writes(&format!("{DELETE_TWO}\n{NEW_MESSAGE}"));
    let (records, next) = v.events(&["--after", &start]);
    let got: Vec<(&str, &str, &str)> = records
        .iter()
        .map(|r| (r["event"].as_str().unwrap(), r["deleted_for"].as_str().unwrap_or(""), r["chat"].as_str().unwrap()))
        .collect();
    assert_eq!(got, [("message", "", "Alice"), ("deleted", "me", "Alice"), ("deleted", "everyone", "Alice")]);
    assert_eq!((records[1]["token"].as_i64(), records[2]["token"].as_i64()), (Some(1000), Some(1001)));
    let keys: Vec<&str> = records[1].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(keys, ["event", "cursor", "time", "ts", "chat_id", "chat", "type", "token", "deleted_for"], "no text");
    assert_eq!(next, "4.0.3");
    assert_eq!(records[2]["cursor"], "4.0.3", "the cursor of the last record is the end");
    assert!(v.events(&["--after", &next]).0.is_empty(), "each event once");

    // part by part: --limit
    let (first, c1) = v.events(&["--after", &start, "--limit", "2"]);
    assert_eq!((first.len(), c1.as_str()), (2, "4.0.2"));
    let (rest, c2) = v.events(&["--after", &c1]);
    assert_eq!((rest.len(), rest[0]["deleted_for"].as_str(), c2.as_str()), (1, Some("everyone"), "4.0.3"));
    // text: no text of the deleted message either
    let (rc, out, _) = v.run(&["events", "--after", &c1]);
    assert_eq!(rc, 0);
    assert!(out.lines().next().unwrap().ends_with("[Alice] a message was deleted (for everyone)"), "{out}");
    // tsv: the same columns for every kind of event, the cursor on stderr
    let (rc, out, err) = v.run(&["--format", "tsv", "events", "--after", &start]);
    assert_eq!((rc, err.trim()), (0, "cursor 4.0.3"));
    let rows: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect()).collect();
    let deleted_for = rows[0].iter().position(|c| *c == "deleted_for").unwrap();
    assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{out}");
    assert_eq!(rows[2][deleted_for], "me");
}

#[test]
fn cursors_of_another_kind_and_ahead() {
    let v = Viber::new(true);
    for bad in ["3.0", "3", "3.0.1.4", "x"] {
        let (rc, out, err) = v.run(&["events", "--after", bad]);
        assert_eq!((rc, out.as_str()), (1, ""), "{bad}");
        assert!(err.starts_with(&format!("viberdb: bad cursor '{bad}': a cursor is EVENT.REACTION.DELETION")), "{err}");
    }
    let (rc, _, err) = v.run(&["watch", "--since", "3.0"]);
    assert_eq!((rc, err.starts_with("viberdb: bad cursor '3.0'")), (1, true), "{err}");
    // ahead of the history: from the current end, with a warning
    let (rc, out, err) = v.run(&["--format", "json", "events", "--after", "99.0.7"]);
    assert_eq!(rc, 0, "{err}");
    assert!(err.contains("the cursor is ahead of the history (event 99 > 3, deletion 7 > 1)"), "{err}");
    assert_eq!(out.trim(), r#"{"event":"cursor","cursor":"3.0.1"}"#);
}

#[test]
fn events_wait_for_the_first_event() {
    let mut v = Viber::new(true);
    let (_, start) = v.events(&[]);
    // nothing comes: back after the time, only the cursor
    let t = std::time::Instant::now();
    let (records, c) = v.events(&["--after", &start, "--wait", "1", "--interval", "0.2"]);
    assert!(records.is_empty() && c == start);
    assert!(t.elapsed() >= std::time::Duration::from_secs(1));
    // a message while it waits: back with it
    let mut w = v.spawn(&["--format", "json", "events", "--after", &start, "--wait", "60", "--interval", "0.2"]);
    std::thread::sleep(std::time::Duration::from_millis(500));
    let t = std::time::Instant::now();
    v.writes(NEW_MESSAGE);
    let m = w.next(30).expect("the new message");
    assert_eq!((m["event"].as_str(), m["text"].as_str()), (Some("message"), Some("новое")));
    assert_eq!(w.next(5).unwrap()["cursor"], "4.0.1");
    assert_eq!(w.exit_code(10), Some(0));
    assert!(t.elapsed() < std::time::Duration::from_secs(20));
    // limits
    for bad in [&["--wait", "121"][..], &["--interval", "0.1"], &["--interval", "61"]] {
        let (rc, _, err) = v.run(&[&["events", "--after", &start], bad].concat());
        assert_eq!(rc, 1, "{bad:?}: {err}");
    }
}

#[test]
fn a_plain_copy_does_not_wait_or_watch() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let t = std::time::Instant::now();
    let (rc, out, err) = viberdb(&["--plain", plain, "--format", "json", "events", "--after", "1.0.5", "--wait", "60"]);
    assert_eq!(rc, 0, "{err}");
    assert!(t.elapsed() < std::time::Duration::from_secs(30), "no waiting");
    let lines: Vec<serde_json::Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.len(), 3, "two messages after 1, the cursor");
    assert_eq!(lines[2]["cursor"], "3.0.5", "the deletion part stays: a copy has no journal");
    let (rc, _, err) = viberdb(&["--plain", plain, "watch"]);
    assert_eq!(rc, 1);
    assert!(err.starts_with("viberdb: watch follows a Viber profile; a plain copy does not change"), "{err}");
}

#[test]
fn watch_prints_messages_and_deletions_as_they_come() {
    let mut v = Viber::new(true);
    let w = v.watch(&[]);
    v.writes(NEW_MESSAGE);
    let m = w.next(30).expect("the new message");
    assert_eq!(
        (m["event"].as_str(), m["text"].as_str(), m["cursor"].as_str()),
        (Some("message"), Some("новое"), Some("4.0.1"))
    );
    v.writes(DELETE_TWO);
    let a = w.next(30).expect("a deletion");
    let b = w.next(30).expect("another deletion");
    let got = [a["deleted_for"].as_str(), b["deleted_for"].as_str()];
    assert_eq!(got, [Some("me"), Some("everyone")]);
    assert_eq!(b["cursor"], "4.0.3");
    assert!(w.next(1).is_none(), "nothing more");
    let (rc, _, err) = v.run(&["watch", "--interval", "0.1"]);
    assert_eq!((rc, err.trim()), (1, "viberdb: --interval must be between 0.2 and 60 seconds"));
}

#[test]
fn watch_since_a_cursor_then_new_events() {
    let mut v = Viber::new(true);
    let (_, start) = v.events(&[]);
    v.writes(DELETE_TWO);
    let w = v.watch(&["--since", &start]);
    let first = w.next(5).expect("what came since the cursor");
    assert_eq!(first["deleted_for"], "me");
    assert_eq!(w.next(5).unwrap()["deleted_for"], "everyone");
}

#[test]
fn two_watchers_get_each_event_once() {
    let mut v = Viber::new(true);
    assert_eq!(v.run(&["chats"]).0, 0); // the cache is there
    let (a, b) = (v.watch(&[]), v.watch(&["--chat", "Alice"]));
    let meta = v.cache().join("viberdb").join(format!("{PHONE}.db.json"));
    let synced = |p: &Path| fs::read_to_string(p).unwrap();
    let before = synced(&meta);
    v.writes(NEW_MESSAGE);
    for w in [&a, &b] {
        assert_eq!(w.next(30).expect("the message")["text"], "новое");
    }
    std::thread::sleep(std::time::Duration::from_secs(1));
    for w in [&a, &b] {
        assert!(w.next(1).is_none(), "once");
    }
    assert_ne!(synced(&meta), before, "synced");
    let after = synced(&meta);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(synced(&meta), after, "no change of the live files, nothing written");
}

#[test]
fn a_burst_comes_out_in_order() {
    let mut v = Viber::new(true);
    let w = v.watch(&[]);
    let mut next_id = 4;
    for _ in 0..10 {
        let rows: Vec<String> = (0..5)
            .map(|k| {
                let id = next_id + k;
                format!("({id}, {}, 0, 10, 2, {}, 1, 'burst {id}', null, '', '')", 1765000180000_i64 + id, 2000 + id)
            })
            .collect();
        v.writes(&format!("insert into Events values {}", rows.join(", ")));
        next_id += 5;
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let mut texts = Vec::new();
    while texts.len() < 50 {
        let r = w.next(30).expect("all of the burst");
        texts.push(r["text"].as_str().unwrap().to_string());
    }
    let want: Vec<String> = (4..54).map(|i| format!("burst {i}")).collect();
    assert_eq!(texts, want, "in order, none twice");
    assert!(w.next(1).is_none());
}

#[test]
fn watch_stops_when_the_cache_is_removed() {
    let v = Viber::new(true);
    let mut w = v.watch(&[]);
    fs::remove_dir_all(v.cache().join("viberdb")).unwrap();
    assert_eq!(w.exit_code(30), Some(1));
    w.stderr_until("was removed (uninstall?); stopping", 5);
    assert!(!v.cache().join("viberdb").exists(), "not built again");
}

/// Linux reports a closed pipe to poll(2) with POLLERR; other systems are not checked in CI.
#[cfg(target_os = "linux")]
#[test]
fn watch_stops_when_its_reader_goes() {
    let v = Viber::new(true);
    let mut child =
        v.command(&["watch", "--interval", "0.2"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let err = lines_of(child.stderr.take().unwrap());
    while let Ok(l) = err.recv_timeout(std::time::Duration::from_secs(60)) {
        if l.contains("watching from cursor") {
            break;
        }
    }
    drop(child.stdout.take()); // the reader closes its end
    let mut w = Running { child, out: std::sync::mpsc::channel().1, err };
    assert_eq!(w.exit_code(10), Some(0));
}

#[test]
fn a_call_record_changed_after_the_call_is_edited() {
    let mut v = Viber::new(true);
    v.writes(
        "insert into Events values (4, 1765000180000, 1, 10, 1, 1003, 80, '',
            '{\"desktop_info\":{\"call_type\":0,\"call_status\":1}}', '', '')",
    );
    let (calls, start) = v.events(&["--after", "3.0.1"]);
    assert_eq!((calls.len(), calls[0]["type"].as_str()), (1, Some("call")));
    v.writes("update Events set Info = '{\"desktop_info\":{\"call_type\":0,\"call_status\":4}}' where EventID = 4");
    let (records, next) = v.events(&["--after", &start]);
    assert_eq!(records.len(), 1, "{records:?}");
    let e = &records[0];
    assert_eq!(
        (e["event"].as_str(), e["type"].as_str(), e["edit_of"].as_i64()),
        (Some("edited"), Some("call"), Some(1003))
    );
    assert_eq!(next, "4.0.2");
    // a cursor from before the call: the call as it is now, once
    let (all, _) = v.events(&["--after", "3.0.1"]);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["event"], "message");
}
