//! The command line as a whole: the built binary on a small plain database.

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// Contacts 1 (owner) and 2 (Alice), direct chat 10, three incoming messages.
fn plain_db(dir: &Path) -> PathBuf {
    let path = dir.join("plain.db");
    let con = rusqlite::Connection::open(&path).unwrap();
    con.execute_batch(
        "create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
         create table ChatRelation(ChatID INT, ContactID INT);
         create table ChatInfo(ChatID INT, Name TEXT);
         create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                             MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
         insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002');
         insert into ChatRelation values (10, 1), (10, 2);
         insert into ChatInfo values (10, '');
         insert into Events values (1, 1765000000000, 0, 10, 2, 1000, 1, 'Привет', null, '', ''),
                                   (2, 1765000060000, 0, 10, 2, 1001, 1, 'hi', null, '', ''),
                                   (3, 1765000120000, 1, 10, 1, 1002, 1, 'ПРИВЕТ всем', null, '', '');",
    )
    .unwrap();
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

#[test]
fn errors_go_to_stderr_with_exit_code() {
    let d = tempfile::tempdir().unwrap();
    let db = plain_db(d.path());
    let plain = db.to_str().unwrap();
    let (rc, out, err) = viberdb(&["--plain", plain, "messages", "nobody"]);
    assert_eq!((rc, out.as_str(), err.as_str()), (1, "", "viberdb: no chat matches 'nobody'; see `viberdb chats`\n"));
    let (rc, _, err) = viberdb(&["--plain", plain, "attachments", "10"]);
    assert_eq!((rc, err.starts_with("viberdb: attachments need a profile")), (1, true), "{err}");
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
