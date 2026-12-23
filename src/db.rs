//! SQLite helpers shared by the profile (config.db) and the queries (the decrypted copy).

use std::fs;
use std::io;
use std::path::Path;
use std::thread::sleep;
use std::time::Duration;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, MAIN_DB, OpenFlags};
use serde_json::Value;

use crate::error::{IoContext, Result, fail};
use crate::live::{self, State};
use crate::wal::Wal;

/// How long a reader of the cache waits while a sync writes pages (longer than any sync takes).
const READ_BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// Read-only connection; the path is passed as is, not as a URI.
pub fn open_ro(path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let con = Connection::open_with_flags(path, flags)?;
    con.busy_timeout(READ_BUSY_TIMEOUT)?;
    Ok(con)
}

/// An unencrypted SQLite file of the Viber profile (config.db) for reading, the way the live database is
/// read (spec 001 FR-018): the file and its WAL are read as bytes while their size and mtime stay, the
/// committed WAL frames go over the pages in memory, and SQLite opens that image in memory, read-only.
/// No SQLite lock on the profile, no journal or -shm next to it.
pub fn open_profile_file(path: &Path) -> Result<Connection> {
    for attempt in 1..=live::TRIES {
        let before = State::of(path);
        let read = read_files(path);
        if State::of(path) == before {
            let (db, wal) = read?;
            let image = image(path, db, wal)?;
            let mut con = Connection::open_in_memory()?;
            con.deserialize_read_exact(MAIN_DB, image.as_slice(), image.len(), true)?;
            return Ok(con);
        }
        sleep(Duration::from_millis(100 * u64::from(attempt)));
    }
    fail(format!("{} kept changing while it was read; try again", path.display()))
}

fn read_files(path: &Path) -> Result<(Vec<u8>, Vec<u8>)> {
    let db = fs::read(path).at(path)?;
    let wal_path = live::wal_path(path);
    let wal = match fs::read(&wal_path) {
        Ok(w) => w,
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e).at(&wal_path),
    };
    Ok((db, wal))
}

/// The database file with the committed WAL applied, as a rollback journal database (bytes 18-19 = 1).
fn image(path: &Path, mut db: Vec<u8>, wal: Vec<u8>) -> Result<Vec<u8>> {
    if db.len() < 100 {
        return if db.is_empty() { Ok(db) } else { fail(format!("{}: not an SQLite database", path.display())) };
    }
    let page_size = match u16::from_be_bytes([db[16], db[17]]) {
        1 => 65536,
        n => usize::from(n),
    };
    if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
        return fail(format!("{}: not an SQLite database", path.display()));
    }
    let wal = Wal::parse(wal, page_size).map_err(|e| crate::error::Error::Msg(format!("{}: {e}", path.display())))?;
    if let Some(pages) = wal.db_pages() {
        // as SQLite: a commit cannot make the database larger than the file and the frames together
        let most = db.len() + 65536 + wal.frames() * page_size;
        if pages as usize * page_size > most {
            return fail(format!(
                "{}: the WAL claims {pages} pages, more than the file and the journal hold",
                path.display()
            ));
        }
        db.resize(pages as usize * page_size, 0);
        for pgno in 1..=pages {
            if let Some(p) = wal.page(pgno) {
                let at = (pgno as usize - 1) * page_size;
                db[at..at + page_size].copy_from_slice(p);
            }
        }
    }
    if db.len() >= 100 {
        db[18] = 1; // the WAL is applied: the image is an ordinary database
        db[19] = 1;
    }
    Ok(db)
}

/// A column value as JSON: integers stay integers, blobs become hex strings.
pub fn json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::from(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map(Value::Number).unwrap_or(Value::Null),
        ValueRef::Text(t) => Value::from(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::from(crate::keys::hex(b)),
    }
}

/// Runs `f` inside one read transaction of `con`: its queries see one state of the database, even when
/// another process syncs it meanwhile (the sync waits for the end of the transaction).
pub fn snapshot<T>(con: &Connection, f: impl FnOnce() -> Result<T>) -> Result<T> {
    con.execute_batch("BEGIN")?;
    let r = f();
    let end = con.execute_batch(if r.is_ok() { "COMMIT" } else { "ROLLBACK" });
    let r = r?;
    end?;
    Ok(r)
}

/// A JSON value (a token, an id) as an SQL value to bind: integers stay integers.
pub fn sql_value(v: &Value) -> rusqlite::types::Value {
    use rusqlite::types::Value as Sql;
    match v {
        Value::Null => Sql::Null,
        Value::Bool(b) => Sql::Integer(i64::from(*b)),
        Value::Number(n) => match n.as_i64() {
            Some(i) => Sql::Integer(i),
            None => n.as_f64().map_or(Sql::Null, Sql::Real),
        },
        Value::String(s) => Sql::Text(s.clone()),
        other => Sql::Text(other.to_string()),
    }
}

/// A column value as text; NULL is the empty string.
pub fn text(v: ValueRef<'_>) -> String {
    match json(v) {
        Value::Null => String::new(),
        Value::String(s) => s,
        other => other.to_string(),
    }
}

/// Viber wraps names in bidi isolation marks; drop them and surrounding spaces.
pub fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}'))
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(con: &Connection) -> Vec<String> {
        let mut st = con.prepare("select name from t order by rowid").unwrap();
        st.query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect()
    }

    #[test]
    fn profile_file_with_its_wal_is_read_without_touching_it() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.db");
        let writer = Connection::open(&path).unwrap();
        writer.execute_batch("pragma journal_mode=wal; pragma wal_autocheckpoint=0; create table t(name);").unwrap();
        writer.execute_batch("insert into t values ('a'); insert into t values ('b');").unwrap();
        let files = |dir: &Path| {
            let mut v: Vec<_> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name()).collect();
            v.sort();
            v
        };
        let before = (files(d.path()), State::of(&path), fs::read(live::wal_path(&path)).unwrap());
        let con = open_profile_file(&path).unwrap();
        assert_eq!(names(&con), ["a", "b"], "the committed rows of the WAL");
        assert!(con.execute_batch("insert into t values ('c')").is_err(), "read-only");
        // the writer is not blocked by the reader
        writer.execute_batch("insert into t values ('d')").unwrap();
        assert_eq!(names(&con), ["a", "b"]);
        drop(con);
        assert_eq!(before.0, files(d.path()));
        drop(writer); // checkpoints, the WAL goes
        assert_eq!(names(&open_profile_file(&path).unwrap()), ["a", "b", "d"]);
    }

    #[test]
    fn a_wal_cannot_claim_a_huge_database() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.db");
        Connection::open(&path).unwrap().execute_batch("create table t(name); insert into t values ('x');").unwrap();
        let page1 = fs::read(&path).unwrap()[..4096].to_vec();
        let mut w = crate::sample::WalWriter::new(4096, (1, 2), false);
        w.frame(1, &page1, 1_000_000); // 4 GB after the commit
        fs::write(live::wal_path(&path), w.bytes()).unwrap();
        let err = open_profile_file(&path).err().unwrap().to_string();
        assert!(err.contains("the WAL claims 1000000 pages"), "{err}");
    }

    #[test]
    fn profile_file_in_rollback_mode() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("config.db");
        Connection::open(&path).unwrap().execute_batch("create table t(name); insert into t values ('x');").unwrap();
        assert_eq!(names(&open_profile_file(&path).unwrap()), ["x"]);
        fs::write(&path, b"not a database at all, but long enough to have a header of one hundred bytes ......")
            .unwrap();
        assert!(open_profile_file(&path).is_err());
        assert!(open_profile_file(&d.path().join("none.db")).is_err());
    }

    #[test]
    fn clean_drops_bidi_marks() {
        assert_eq!(clean(" \u{2068}Alice\u{2069}\u{200e} "), "Alice");
    }
}
