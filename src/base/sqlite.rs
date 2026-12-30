//! SQLite helpers of the program: read-only connections, column values as JSON and text, one read
//! transaction.

use std::path::Path;
use std::time::Duration;

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::base::error::{IoContext, Result};

/// How long a reader of the cache waits while a sync writes pages (longer than any sync takes).
const READ_BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// Read-only connection; the path is passed as is, not as a URI.
pub fn open_ro(path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let con = Connection::open_with_flags(path, flags)?;
    con.busy_timeout(READ_BUSY_TIMEOUT)?;
    Ok(con)
}

/// Copies the database `from` as it is between two changes: a read transaction keeps a writer (another viberdb
/// that updates that backup copy) out while the bytes are read.
pub fn copy_file(from: &Path, to: &Path) -> Result<()> {
    let con = open_ro(from)?;
    snapshot(&con, || {
        con.query_row("select count(*) from sqlite_master", [], |r| r.get::<_, i64>(0))?;
        std::fs::copy(from, to).at(to)?;
        Ok(())
    })
}

/// Writes the database anew without free pages; the temporary one stays in memory, not in the directory of
/// temporary files of the system, where the texts would lie outside of the copy.
pub fn vacuum(path: &Path) -> Result<()> {
    Ok(Connection::open(path)?.execute_batch("PRAGMA temp_store = MEMORY; VACUUM")?)
}

/// A column value as JSON: integers stay integers, blobs become hex strings.
pub fn json(v: ValueRef<'_>) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => Value::from(i),
        ValueRef::Real(f) => serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number),
        ValueRef::Text(t) => Value::from(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::from(crate::base::hash::hex(b)),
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
