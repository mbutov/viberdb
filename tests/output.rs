//! What the commands print on histories with rare data (#334): records of different kinds in one table, people
//! without a name, two chats of one phone, messages without a time or a chat; a synthetic plain database.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// Two contacts of one phone with a chat each (10, 11), one with no name (4), two of one name (5, 6), a group (20);
/// a reply, a call, a deleted and an edited message, a message without a time, one without a chat.
const HISTORY: &str = r#"
    create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT);
    create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
    create table ChatRelation(ChatID INTEGER, ContactID INTEGER, PGRole INTEGER);
    create table Events(EventID INTEGER PRIMARY KEY, TimeStamp INTEGER, Direction INTEGER, ChatID INTEGER,
                        ContactID INTEGER, Token INTEGER, MessageType INTEGER, Body TEXT, Info TEXT,
                        PayloadPath TEXT, ThumbnailPath TEXT);
    create table Reactions(ReactionID INTEGER PRIMARY KEY, ChatID INTEGER, MessageToken INTEGER, ContactID INTEGER,
                           ReactionType TEXT, TimeStamp INTEGER, Token INTEGER);
    insert into Contact values (1, 'Me', '', '+375000000001', 'm1'), (2, 'Alice', '', '+375000000002', 'm2'),
                               (3, 'Alice work', '', '+375000000002', 'm3'), (4, '', '', '', 'm4'),
                               (5, 'Ann', '', '+375000000005', 'm5'), (6, 'Ann', '', '+375000000006', 'm6');
    insert into ChatInfo values (10, '', null, 0, 255), (11, '', null, 0, 255), (20, 'Family', 7001, 4, 255);
    insert into ChatRelation values (10, 1, 1), (10, 2, 1), (11, 1, 1), (11, 3, 1), (20, 1, 2), (20, 4, 1),
                                    (20, 5, 1), (20, 6, 1);
    insert into Events values
        (1, 1765000000000, 0, 10, 2, 5000000000000000001, 1, 'hello', null, '', ''),
        (2, 1765000060000, 0, 11, 3, 5000000000000000002, 1, 'from work', null, '', ''),
        (3, 1765000120000, 0, 20, 4, 5000000000000000003, 1, 'https://example.com/a', null, '', ''),
        (4, 1765000180000, 0, 20, 5, 5000000000000000004, 1, 'https://example.com/b', null, '', ''),
        (5, 1765000240000, 0, 20, 6, 5000000000000000005, 1, 'https://example.com/c', null, '', ''),
        (6, 0, 0, 20, 6, 5000000000000000006, 1, 'timeless', null, '', ''),
        (7, 1765000300000, 0, null, 2, 5000000000000000007, 1, 'homeless', null, '', '');
"#;

fn database(dir: &Path, name: &str, more: &str) -> PathBuf {
    let path = dir.join(name);
    rusqlite::Connection::open(&path).unwrap().execute_batch(&format!("{HISTORY}{more}")).unwrap();
    path
}

fn run(db: &Path, args: &[&str]) -> (i32, String, String) {
    run_in("UTC", db, args)
}

fn run_in(zone: &str, db: &Path, args: &[&str]) -> (i32, String, String) {
    let r = Command::new(BIN).args(["--plain", db.to_str().unwrap()]).args(args).env("TZ", zone).output().unwrap();
    (r.status.code().unwrap_or(-1), String::from_utf8(r.stdout).unwrap(), String::from_utf8(r.stderr).unwrap())
}

fn json(db: &Path, args: &[&str]) -> Vec<Value> {
    let (rc, out, err) = run(db, &[&["--format", "json"], args].concat());
    assert_eq!(rc, 0, "{args:?}: {err}");
    out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn of(rows: &[Value], key: &str) -> Vec<String> {
    rows.iter().map(|r| r[key].as_str().map_or_else(|| r[key].to_string(), str::to_string)).collect()
}

#[test]
fn a_phone_of_two_chats_names_both() {
    let d = tempfile::tempdir().unwrap();
    let db = database(d.path(), "a.db", "");
    let (rc, _, err) = run(&db, &["messages", "+375 00 000 00 02"]);
    assert!(rc == 1 && err.contains("2 chats match") && err.contains("Alice work"), "{err}");
}

#[test]
fn people_without_a_name_and_of_one_name_are_told_apart() {
    let d = tempfile::tempdir().unwrap();
    let db = database(d.path(), "a.db", "");
    assert!(of(&json(&db, &["members", "Family"]), "name").contains(&"contact 4".to_string()));
    assert!(of(&json(&db, &["stats", "--by", "from"]), "contact").contains(&"contact 4".to_string()));
    let links = json(&db, &["links", "--summary", "--by", "from"]);
    let mut ids = of(&links, "sender_id");
    ids.sort();
    assert_eq!(ids, ["4", "5", "6"], "{links:?}");
}

#[test]
fn a_search_reaches_messages_without_a_chat_and_refuses_what_matches_everything() {
    let d = tempfile::tempdir().unwrap();
    let db = database(d.path(), "a.db", "");
    let found = json(&db, &["search", "homeless", "--context", "18446744073709551615"]);
    assert_eq!((of(&found, "text"), &found[0]["hit"]), (vec!["homeless".to_string()], &true.into()));
    assert_eq!(json(&db, &["search", "work", "--context", "1", "--from", ""]).len(), 1);
    for args in [&["search", "\u{200e}"][..], &["search", "...", "--forms"], &["search", "?!", "--fuzzy"]] {
        let (rc, _, err) = run(&db, args);
        assert!(rc == 1 && err.contains("nothing to search for"), "{args:?}: {err}");
    }
}

#[test]
fn sql_keeps_every_column_and_takes_a_comment_first() {
    let d = tempfile::tempdir().unwrap();
    let db = database(d.path(), "a.db", "");
    let (rc, out, err) =
        run(&db, &["sql", "-- two of a name\nselect 1 as a, 2 as a, 3 as b, 4 as a", "--format", "json"]);
    assert_eq!((rc, out.trim()), (0, r#"{"a":1,"a:1":2,"b":3,"a:2":4}"#), "{err}");
}

#[test]
fn a_diff_knows_its_chat_and_the_messages_without_a_time() {
    let d = tempfile::tempdir().unwrap();
    let old = database(d.path(), "old.db", "");
    // the new one begins later: what is older is not deleted, a message without a time changes nothing
    let new = database(d.path(), "new.db", "delete from Events where EventID in (1, 2)");
    let diff = |more: &[&str]| {
        let args = [&["diff", old.to_str().unwrap(), new.to_str().unwrap()], more].concat();
        let r = Command::new(BIN).args(args).output().unwrap();
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (r.status.code().unwrap_or(-1), text(r.stdout), text(r.stderr))
    };
    let (rc, out, err) = diff(&[]);
    assert!(rc == 0 && !out.contains("deleted"), "{out}{err}");
    let (rc, _, err) = diff(&["--chat", "Nobody"]);
    assert!(rc == 1 && err.contains("no chat matches 'Nobody'"), "{err}");
    let (rc, _, err) = diff(&["--chat", "Alice"]);
    assert_eq!(rc, 0, "an exact name: {err}");
}

#[test]
fn rows_of_two_dimensions_stay_together_by_the_total_of_the_first() {
    let d = tempfile::tempdir().unwrap();
    // Family: 4 messages in 2 months; the chat 10: 3 in one
    let more = "insert into Events values (20, 1760000000000, 0, 20, 5, 20, 1, 'x', null, '', ''),
                    (21, 1765000000001, 0, 10, 2, 21, 1, 'x', null, '', ''),
                    (22, 1765000000002, 0, 10, 2, 22, 1, 'x', null, '', '');
                delete from Events where EventID in (2, 6, 7);
                update Events set TimeStamp = 1760000000001 where EventID = 5;";
    let db = database(d.path(), "a.db", more);
    let rows = json(&db, &["stats", "--by", "chat,month"]);
    assert_eq!(of(&rows, "chat_id"), ["20", "20", "10"], "{rows:?}");
}

#[test]
fn the_filter_at_the_epoch_is_a_filter() {
    let d = tempfile::tempdir().unwrap();
    let db = database(d.path(), "a.db", "");
    assert_eq!(json(&db, &["messages", "Family", "--until", "1970-01-01"]).len(), 0);
    let (rc, _, err) = run(&db, &["watch", "--since", "99999999999999999d"]);
    assert_eq!(rc, 1, "{err}");
}

#[test]
fn a_newer_schema_is_told() {
    let d = tempfile::tempdir().unwrap();
    let versions =
        "create table Versions(VersionNumber TEXT, TimeStamp INT); insert into Versions values ('999.0.0.0', 1);";
    let db = database(d.path(), "a.db", versions);
    let (rc, _, err) = run(&db, &["chats"]);
    assert!(rc == 0 && err.contains("schema 999.0.0.0, newer than this viberdb knows"), "{err}");
}

/// The night the clocks go back has one hour twice: `--since` takes both, `--until` neither.
#[test]
#[cfg(unix)]
fn the_repeated_hour_of_autumn() {
    let d = tempfile::tempdir().unwrap();
    // 2025-10-26 in Berlin: 02:30 summer time is 00:30 UTC, 02:30 winter time is 01:30 UTC
    let more = "insert into Events values (30, 1761438600000, 0, 10, 2, 30, 1, 'summer', null, '', ''),
                                          (31, 1761442200000, 0, 10, 2, 31, 1, 'winter', null, '', '');";
    let db = database(d.path(), "a.db", more);
    let texts = |args: &[&str]| {
        let (rc, out, err) = run_in("Europe/Berlin", &db, &[&["--format", "json", "messages", "Alice"], args].concat());
        assert_eq!(rc, 0, "{err}");
        let rows: Vec<Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        of(&rows, "text")
    };
    let hour = ["--since", "2025-10-26 02:00", "--until", "2025-10-26 03:00"];
    assert_eq!(texts(&hour), ["summer", "winter"]);
}
