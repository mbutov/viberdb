//! `calls` (spec 009) on the synthetic histories of 27.x (schema 69) and 29.x (schema 83) with the same calls:
//! the same records on both (SC-002), the outcome by the codes, missed calls and the call back, totals.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[path = "support/history.rs"]
mod history;

use history::{Schema, T0};

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// Five calls on top of message 17 (an incoming call of Alice, status 2, no duration): Alice talks (4, 125 s),
/// calls and does not get through (6), is called back by the owner (4, 30 s), calls and is answered on the
/// phone (9); Bob calls the group Family and does not get through (6). (id, minute, outgoing, chat, contact,
/// status, duration)
const CALLS: [(i64, i64, i64, i64, i64, i64, i64); 5] = [
    (60, 100, 0, 10, 2, 4, 125),
    (61, 110, 0, 10, 2, 6, 0),
    (62, 120, 1, 10, 1, 4, 30),
    (63, 130, 0, 10, 2, 9, 0),
    (64, 140, 0, 20, 3, 6, 0),
];

fn write(dir: &Path, schema: Schema) -> PathBuf {
    let path = dir.join(format!("{schema:?}.db"));
    let mut sql = history::sql(schema);
    if schema.is_27() {
        sql.push_str("update Calls set Duration = 0 where EventID = 17;\n");
        for (id, minute, out, chat, contact, status, duration) in CALLS {
            sql.push_str(&format!(
                "insert into Events values ({id}, {}, {out}, 1, {chat}, {contact}, {});
                 insert into Calls(EventID, Type, Duration, Status) values ({id}, 0, {duration}, {status});\n",
                T0 + minute * 60000,
                3000 + id
            ));
        }
    } else {
        sql.push_str(
            "alter table Events add column Duration INTEGER; update Events set Duration = 0 where EventID = 17;\n",
        );
        for (id, minute, out, chat, contact, status, duration) in CALLS {
            sql.push_str(&format!(
                "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                                    Duration)
                 values ({id}, {}, {out}, {chat}, {contact}, {}, 80, '',
                         '{{\"desktop_info\": {{\"call_type\": 0, \"call_status\": {status}}}}}', {duration});\n",
                T0 + minute * 60000,
                3000 + id
            ));
        }
    }
    rusqlite::Connection::open(&path).unwrap().execute_batch(&sql).unwrap();
    path
}

/// `calls` on a plain copy: (records, stderr).
fn calls(db: &Path, args: &[&str]) -> (Vec<Value>, String) {
    let r = Command::new(BIN)
        .args(
            [&["--plain", db.to_str().unwrap(), "--account", history::OWNER, "--format", "json", "calls"], args]
                .concat(),
        )
        .env("VIBERDB_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    let (out, err) = (String::from_utf8(r.stdout).unwrap(), String::from_utf8(r.stderr).unwrap());
    assert!(r.status.success(), "{args:?}: {err}");
    (out.lines().map(|l| serde_json::from_str(l).unwrap()).collect(), err)
}

fn tokens(records: &[Value]) -> Vec<i64> {
    records.iter().map(|r| r["token"].as_i64().unwrap()).collect()
}

fn both(check: impl Fn(&Path, Schema)) {
    let dir = tempfile::tempdir().unwrap();
    for schema in [Schema::S69, Schema::S83] {
        check(&write(dir.path(), schema), schema);
    }
}

#[test]
fn the_same_calls_on_27_and_29() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (write(dir.path(), Schema::S69), write(dir.path(), Schema::S83));
    let (a, b) = (calls(&old, &[]).0, calls(&new, &[]).0);
    assert_eq!(a.len(), 6, "{a:?}");
    assert_eq!(a, b, "SC-002");
    let first = &a[0];
    assert_eq!(
        (first["token"].as_i64(), first["contact"].as_str(), first["kind"].as_str()),
        (Some(3064), Some("Bobby"), Some("group"))
    );
    let outcome: Vec<(i64, &str, Value)> = a
        .iter()
        .map(|r| (r["token"].as_i64().unwrap(), r["call_outcome"].as_str().unwrap(), r["duration"].clone()))
        .collect();
    assert_eq!(
        outcome,
        [
            (3064, "not_connected", Value::from(0)),
            (3063, "answered_elsewhere", Value::from(0)),
            (3062, "connected", Value::from(30)),
            (3061, "not_connected", Value::from(0)),
            (3060, "connected", Value::from(125)),
            (1017, "not_connected", Value::from(0)),
        ]
    );
    let alice = &a[2];
    assert_eq!((alice["contact"].as_str(), alice["direction"].as_str()), (Some("Alice"), Some("outgoing")));
    assert_eq!(alice["phone"].as_str(), Some("+375000000002"), "of the address book");
    assert!(alice["call_media"].is_null(), "no code tells audio from video");
    assert_eq!(tokens(&calls(&old, &["--oldest", "--limit", "2"]).0), [1017, 3060]);
}

#[test]
fn missed_calls_and_the_call_back() {
    both(|db, schema| {
        let (missed, _) = calls(db, &["--missed"]);
        assert_eq!(tokens(&missed), [3064, 3061, 1017], "{schema:?}");
        let back = |r: &Value| r["called_back"].as_str().map(str::to_string);
        let called_back =
            calls(db, &["--with", "Alice", "--direction", "outgoing"]).0[0]["time"].as_str().map(str::to_string);
        assert_eq!(back(&missed[1]), called_back, "{schema:?}: the owner called Alice back");
        assert_eq!(back(&missed[0]), None, "{schema:?}: nobody called Bob back");
        let until = format!("@{}", T0 + 111 * 60000);
        let (early, _) = calls(db, &["--missed", "--until", &until]);
        assert_eq!(tokens(&early), [3061, 1017], "{schema:?}");
        assert_eq!(back(&early[0]), called_back, "{schema:?}: also when it was after the period");
        assert_eq!(tokens(&calls(db, &["--with", "Bob"]).0), [3064], "{schema:?}");
        assert_eq!(tokens(&calls(db, &["--outcome", "answered_elsewhere"]).0), [3063], "{schema:?}");
        assert_eq!(tokens(&calls(db, &["--chat", "Family"]).0), [3064], "{schema:?}");
        let (none, err) = calls(db, &["--media", "video"]);
        assert!(none.is_empty() && err.contains("does not store whether a call was audio or video"), "{err}");
    });
}

#[test]
fn totals_by_contact_and_month() {
    both(|db, schema| {
        let (rows, _) = calls(db, &["--summary"]);
        let got: Vec<(String, i64, i64, i64, i64, i64)> = rows
            .iter()
            .map(|r| {
                let n = |k: &str| r[k].as_i64().unwrap();
                (
                    r["contact"].as_str().unwrap().to_string(),
                    n("calls"),
                    n("incoming"),
                    n("outgoing"),
                    n("missed"),
                    n("duration"),
                )
            })
            .collect();
        assert_eq!(got, [("Alice".to_string(), 5, 4, 1, 2, 155), ("Bobby".to_string(), 1, 1, 0, 1, 0)], "{schema:?}");
        let (months, _) = calls(db, &["--summary", "--by", "month"]);
        assert_eq!(months.len(), 1, "{schema:?}");
        assert_eq!(
            (months[0]["month"].as_str(), months[0]["calls"].as_i64()),
            (Some("2025-12"), Some(6)),
            "{schema:?}"
        );
    });
}
