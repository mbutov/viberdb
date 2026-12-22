//! The export of unsee viberdb-unsee on a plain (unencrypted) database: plain SQLite ignores the key,
//! so the copy of tables, keys, indexes, views, triggers and header values is tested without Viber.
//! Runs only when VIBERDB_TEST_UNSEE (a built unsee) and VIBERDB_TEST_VIBER_DIR (a directory laid out
//! like a Viber installation: lib/ with Qt, plugins/sqldrivers/ with the SQLite driver) are set; CI
//! builds unsee against the Qt of the distribution (see .github/workflows/test.yml).

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use rusqlite::Connection;

fn setup() -> Option<(PathBuf, PathBuf)> {
    let unsee = env::var_os("VIBERDB_TEST_UNSEE").filter(|v| !v.is_empty())?;
    let viber = env::var_os("VIBERDB_TEST_VIBER_DIR").filter(|v| !v.is_empty())?;
    Some((unsee.into(), viber.into()))
}

fn run(unsee: &Path, viber: &Path, args: &[&Path]) -> (i32, String) {
    let r = Command::new(unsee)
        .args(args)
        .env("VIBER_HEXKEY", "00")
        .env("QT_PLUGIN_PATH", viber.join("plugins"))
        .env("QT_QPA_PLATFORM", "offscreen")
        .env("LD_LIBRARY_PATH", viber.join("lib"))
        .output()
        .expect("cannot run unsee");
    (r.status.code().unwrap_or(-1), String::from_utf8_lossy(&r.stderr).into_owned())
}

fn schema(con: &Connection) -> Vec<(String, String, String)> {
    let mut st = con
        .prepare("select type, name, sql from sqlite_master where sql is not null and name not like 'sqlite_%' order by name")
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
}

fn pragma(con: &Connection, name: &str) -> i64 {
    con.query_row(&format!("pragma {name}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn export_keeps_the_schema_and_the_data() {
    let Some((unsee, viber)) = setup() else {
        eprintln!("skipped: VIBERDB_TEST_UNSEE and VIBERDB_TEST_VIBER_DIR are not set");
        return;
    };
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("viber.db");
    let con = Connection::open(&src).unwrap();
    con.execute_batch(
        "create table Events(EventID integer primary key, ChatID int not null, TimeStamp int default 0, Body text);
         create table Seq(ID integer primary key autoincrement, V text);
         create table Log(EventID int, Note text);
         create index EventsChat on Events(ChatID, TimeStamp);
         create view Recent as select * from Events where TimeStamp > 100;
         create trigger EventsLog after insert on Events begin insert into Log values (new.EventID, 'added'); end;
         insert into Events values (1, 10, 50, 'one'), (2, 10, 150, 'two'), (3, 20, 200, x'00ff');
         insert into Seq(V) values ('a'), ('b'), ('c');
         delete from Seq where ID = 3;
         pragma user_version = 29;
         pragma application_id = 1234;",
    )
    .unwrap();
    drop(con);

    let (rc, err) = run(&unsee, &viber, &[Path::new("check"), &src]);
    assert_eq!(rc, 0, "check: {err}");
    let out = d.path().join("plain.db");
    let (rc, err) = run(&unsee, &viber, &[Path::new("export"), &src, &out]);
    assert_eq!(rc, 0, "export: {err}");
    assert!(!err.contains("not copied") && !err.contains("plain columns"), "{err}");

    let a = Connection::open(&src).unwrap();
    let b = Connection::open(&out).unwrap();
    assert_eq!(schema(&a), schema(&b));
    for p in ["user_version", "application_id"] {
        assert_eq!(pragma(&a, p), pragma(&b, p), "{p}");
    }
    let rows = |c: &Connection, q: &str| -> Vec<String> {
        let mut st = c.prepare(q).unwrap();
        st.query_map([], |r| r.get::<_, rusqlite::types::Value>(0))
            .unwrap()
            .map(|v| format!("{:?}", v.unwrap()))
            .collect()
    };
    for q in [
        "select EventID||'|'||ChatID||'|'||TimeStamp||'|'||hex(Body)||'|'||typeof(Body) from Events order by 1",
        "select ID||'|'||V from Seq order by 1",
        "select name||'|'||seq from sqlite_sequence",
        "select EventID||'|'||Note from Log order by 1",
        "select EventID from Recent order by 1",
    ] {
        assert_eq!(rows(&a, q), rows(&b, q), "{q}");
    }
    // the trigger did not fire while copying (the same 3 rows as in the source) and works in the copy
    let log = "select count(*) from Log";
    assert_eq!(rows(&b, log), ["Integer(3)"]);
    b.execute("insert into Events values (4, 30, 300, 'four')", []).unwrap();
    assert_eq!(rows(&b, log), ["Integer(4)"]);
    // the next AUTOINCREMENT id continues after the copied counter
    b.execute("insert into Seq(V) values ('d')", []).unwrap();
    assert_eq!(rows(&b, "select max(ID) from Seq"), ["Integer(4)"]);
}

#[test]
fn decrypt_in_place_keeps_the_data() {
    // plain SQLite has no encryption: rekey does nothing, but the WAL must be in the file afterwards
    let Some((unsee, viber)) = setup() else { return };
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("viber.db");
    let con = Connection::open(&src).unwrap();
    con.execute_batch(
        "pragma journal_mode=wal; create table Events(EventID integer primary key, Body text);
         insert into Events(Body) values ('one'), ('two');",
    )
    .unwrap();
    // a snapshot: the file and its WAL copied while the writer is open (the rows are only in the WAL)
    let snap = d.path().join("snap.db");
    std::fs::copy(&src, &snap).unwrap();
    std::fs::copy(d.path().join("viber.db-wal"), d.path().join("snap.db-wal")).unwrap();
    drop(con);
    let (rc, err) = run(&unsee, &viber, &[Path::new("decrypt"), &snap]);
    assert_eq!(rc, 0, "decrypt: {err}");
    assert!(!d.path().join("snap.db-wal").exists(), "the WAL went into the file");
    let b = Connection::open(&snap).unwrap();
    assert_eq!(pragma_text(&b, "journal_mode"), "delete");
    assert_eq!(b.query_row("select count(*) from Events", [], |r| r.get::<_, i64>(0)).unwrap(), 2);
}

fn pragma_text(con: &Connection, name: &str) -> String {
    con.query_row(&format!("pragma {name}"), [], |r| r.get(0)).unwrap()
}

#[test]
fn not_a_database_is_exit_code_3() {
    let Some((unsee, viber)) = setup() else { return };
    let d = tempfile::tempdir().unwrap();
    let src = d.path().join("viber.db");
    std::fs::write(&src, vec![0x5a; 8192]).unwrap();
    let (rc, err) = run(&unsee, &viber, &[Path::new("export"), &src, &d.path().join("plain.db")]);
    assert_eq!(rc, 3, "{err}");
}
