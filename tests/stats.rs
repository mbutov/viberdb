//! `stats` (spec 007) on the synthetic histories of 27.x and 29.x: the same counts on both (FR-014), the sums
//! of the rows against the summary and `chats --all` (FR-011), rows with zeros (FR-008), the order and the limit.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[path = "support/history.rs"]
mod history;

use history::Schema;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

fn write(dir: &Path, schema: Schema) -> PathBuf {
    let path = dir.join(format!("{schema:?}.db"));
    history::write(&path, schema);
    path
}

/// A command on a plain copy: (records, stderr).
fn run(db: &Path, args: &[&str]) -> (Vec<Value>, String) {
    let r = Command::new(BIN)
        .args([&["--plain", db.to_str().unwrap(), "--account", history::OWNER, "--format", "json"], args].concat())
        .env("VIBERDB_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    let err = String::from_utf8(r.stderr).unwrap();
    assert!(r.status.success(), "{args:?}: {err}");
    (String::from_utf8(r.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect(), err)
}

fn sum(rows: &[Value], k: &str) -> i64 {
    rows.iter().map(|r| r[k].as_i64().unwrap()).sum()
}

#[test]
fn the_same_counts_on_27_and_29() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (write(dir.path(), Schema::S69), write(dir.path(), Schema::S83));
    for by in [&[][..], &["--by", "chat"], &["--by", "from"], &["--by", "type"], &["--by", "chat,month"]] {
        let args = [&["stats"][..], by].concat();
        assert_eq!(run(&old, &args).0, run(&new, &args).0, "{by:?}");
    }
}

#[test]
fn the_rows_add_up_to_the_summary() {
    let dir = tempfile::tempdir().unwrap();
    let db = write(dir.path(), Schema::S83);
    let summary = run(&db, &["stats"]).0.remove(0);
    let total = summary["messages"].as_i64().unwrap();
    assert!(total > 0);
    assert_eq!(summary["incoming"].as_i64().unwrap() + summary["outgoing"].as_i64().unwrap(), total);
    let chats = run(&db, &["stats", "--by", "chat"]).0;
    assert_eq!(sum(&chats, "messages"), total, "FR-011");
    assert_eq!(sum(&run(&db, &["chats", "--all"]).0, "messages"), total, "FR-011: as chats --all");
    assert_eq!(sum(&chats, "files"), summary["files"].as_i64().unwrap());
    for w in chats.windows(2) {
        assert!(w[0]["messages"].as_i64() >= w[1]["messages"].as_i64(), "the most messages first");
    }
    assert!(chats.iter().all(|c| c["chat_id"].is_i64() && c["kind"].is_string()), "{chats:?}");
    let mine = run(&db, &["stats", "--from", "me"]).0.remove(0);
    assert_eq!(mine["messages"], summary["outgoing"]);
}

#[test]
fn hours_days_and_periods_with_zeros() {
    let dir = tempfile::tempdir().unwrap();
    let db = write(dir.path(), Schema::S69);
    let total = run(&db, &["stats"]).0[0]["messages"].as_i64().unwrap();
    let hours = run(&db, &["stats", "--by", "hour"]).0;
    assert_eq!(hours.len(), 24, "every hour");
    assert_eq!(hours.iter().map(|h| h["hour"].as_i64().unwrap()).collect::<Vec<_>>(), (0..24).collect::<Vec<_>>());
    assert_eq!(sum(&hours, "messages"), total);
    let days = run(&db, &["stats", "--by", "weekday"]).0;
    assert_eq!(days.len(), 7);
    assert_eq!((days[0]["weekday"].as_i64(), days[0]["weekday_name"].as_str()), (Some(1), Some("Monday")));
    let months = run(&db, &["stats", "--by", "month", "--since", "2025-10-01", "--until", "2026-01-01"]).0;
    let periods: Vec<&str> = months.iter().map(|m| m["period"].as_str().unwrap()).collect();
    assert_eq!(periods, ["2025-10", "2025-11", "2025-12"], "within --since and --until, with zeros");
    assert_eq!(months[0]["messages"].as_i64(), Some(0));
    // a message Viber recorded without a time is counted, but the periods do not begin in 1970
    let before = run(&db, &["stats", "--by", "month"]).0;
    let con = rusqlite::Connection::open(&db).unwrap();
    let id: i64 = con.query_row("select min(EventID) from Events where Type = 0", [], |r| r.get(0)).unwrap();
    con.execute("update Events set TimeStamp = 0 where EventID = ?1", [id]).unwrap();
    drop(con);
    let after = run(&db, &["stats", "--by", "month"]).0;
    assert_eq!((after[0]["period"].as_str(), after[0]["messages"].as_i64()), (Some(""), Some(1)), "{after:?}");
    assert!(after.len() <= before.len() + 1, "{after:?}");
    assert_eq!(sum(&after, "messages"), total);
    assert!(!run(&db, &["stats"]).0[0]["first"].as_str().unwrap().starts_with("1970"));
    let (rows, err) = run(&db, &["stats", "--by", "chat", "--limit", "1"]);
    assert_eq!(rows.len(), 1);
    assert!(err.contains("rows not shown (--limit)"), "{err}");
    let names: Vec<String> = run(&db, &["stats", "--by", "chat", "--sort", "name"])
        .0
        .iter()
        .map(|c| c["chat"].as_str().unwrap().to_lowercase())
        .collect();
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "--sort name");
}
