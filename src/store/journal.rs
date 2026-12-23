//! The deletion journal of an account (spec 013, research R3): `<cache>/<phone>.deleted.db`, an SQLite file
//! next to the cache with the deletions the syncs noticed - when, the chat, the token and the event id of
//! the message, for whom it was deleted - and no text. Call records Viber changed after the call are
//! recorded the same way (`call`, reported as `edited`). Its positions are the third part of a cursor.
//!
//! Only a sync writes it, under the lock of the account, one transaction per sync, and only when it noticed
//! a deletion or built the cache anew (a `gap`: deletions before it may be missing). Each write drops the
//! records older than 30 days and all but the last 100 000. Readers open it without creating it; an absent
//! journal is an empty one.

use std::fs::{self, File};
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, params};
use serde_json::Value;

use crate::base::error::{IoContext, Result};
use crate::base::paths;
use crate::base::sqlite;

/// At most this many records are kept (FR-022).
pub const MAX_RECORDS: i64 = 100_000;
/// Records older than this are dropped (FR-022).
pub const MAX_AGE_MS: i64 = 30 * 24 * 3600 * 1000;
/// How long a reader or a writer waits for the other one.
const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

const SCHEMA: &str = "create table if not exists deleted(
    pos integer primary key autoincrement,
    noticed integer not null,
    kind text not null,
    chat_id integer,
    token integer,
    event_id integer)";

/// A deletion noticed by a sync.
#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    /// `everyone` (the message turned into code 72), `me` (its row is gone) or `call` (a call record
    /// changed)
    pub kind: &'static str,
    pub chat_id: i64,
    pub token: Value,
    pub event_id: i64,
}

/// A record of the journal.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub pos: i64,
    /// epoch ms
    pub noticed: i64,
    /// `everyone`, `me`, `call` or `gap`
    pub kind: String,
    pub chat_id: Option<i64>,
    pub token: Value,
    pub event_id: Option<i64>,
}

/// Opens the journal for writing, creating it private (0600) when absent.
fn open_rw(path: &Path) -> Result<Connection> {
    if !path.exists() {
        File::options().create(true).truncate(false).write(true).open(path).at(path)?;
    }
    paths::chmod(path, 0o600).at(path)?;
    let con = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    con.busy_timeout(BUSY_TIMEOUT)?;
    con.execute_batch(SCHEMA)?;
    Ok(con)
}

/// Appends `gone` (nothing at all when it is empty: nothing is written) and drops what is over the limits.
pub fn append(path: &Path, gone: &[Gone], now_ms: i64) -> Result<()> {
    if gone.is_empty() {
        return Ok(());
    }
    write(path, now_ms, |tx| {
        let mut st =
            tx.prepare("insert into deleted(noticed, kind, chat_id, token, event_id) values (?1, ?2, ?3, ?4, ?5)")?;
        for g in gone {
            st.execute(params![now_ms, g.kind, g.chat_id, sqlite::sql_value(&g.token), g.event_id])?;
        }
        Ok(())
    })
}

/// A gap: the cache was built anew without comparing it with the old one, deletions before may be missing.
pub fn gap(path: &Path, now_ms: i64) -> Result<()> {
    write(path, now_ms, |tx| {
        tx.execute("insert into deleted(noticed, kind) values (?1, 'gap')", [now_ms])?;
        Ok(())
    })
}

fn write(path: &Path, now_ms: i64, add: impl FnOnce(&Connection) -> rusqlite::Result<()>) -> Result<()> {
    let mut con = open_rw(path)?;
    let tx = con.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    add(&tx)?;
    tx.execute(
        "delete from deleted where noticed < ?1 or pos <= (select max(pos) from deleted) - ?2",
        params![now_ms - MAX_AGE_MS, MAX_RECORDS],
    )?;
    tx.commit()?;
    Ok(())
}

/// Removes a journal that cannot be written (damaged): the next write starts a new one.
pub fn remove(path: &Path) {
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(crate::base::paths::with_suffix(path, "-journal"));
}

/// The journal opened for reading.
pub struct Journal {
    con: Connection,
}

impl Journal {
    /// None when there is no journal (yet). Opened read-write, never created: a reader rolls back what a
    /// killed writer left (a hot rollback journal) instead of failing.
    pub fn open(path: &Path) -> Result<Option<Journal>> {
        if !path.exists() {
            return Ok(None);
        }
        let con =
            Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        con.busy_timeout(BUSY_TIMEOUT)?;
        let has: i64 = con.query_row("select count(*) from sqlite_master where name = 'deleted'", [], |r| r.get(0))?;
        Ok((has > 0).then_some(Journal { con }))
    }

    /// Runs `f` inside one read transaction of the journal (see sqlite::snapshot).
    pub fn snapshot<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        sqlite::snapshot(&self.con, f)
    }

    /// The last position ever given (the records may have been dropped since), 0 for none.
    pub fn last(&self) -> Result<i64> {
        let seq: Option<i64> = self
            .con
            .query_row("select seq from sqlite_sequence where name = 'deleted'", [], |r| r.get(0))
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;
        Ok(seq.unwrap_or(0))
    }

    /// The first position still kept and its time; (last + 1, None) when none is.
    pub fn first_kept(&self) -> Result<(i64, Option<i64>)> {
        let first: Option<(i64, i64)> = self
            .con
            .query_row("select pos, noticed from deleted order by pos limit 1", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(Some)
            .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;
        Ok(match first {
            Some((pos, noticed)) => (pos, Some(noticed)),
            None => (self.last()? + 1, None),
        })
    }

    /// The records after `pos` in their order: gaps, and the deletions of `chat_ids` (all chats for None).
    pub fn after(&self, pos: i64, chat_ids: Option<&[i64]>) -> Result<Vec<Entry>> {
        let chats = match chat_ids.filter(|ids| !ids.is_empty()) {
            Some(ids) => format!(
                " and (kind = 'gap' or chat_id in ({}))",
                ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
            ),
            None => String::new(),
        };
        let sql = format!(
            "select pos, noticed, kind, chat_id, token, event_id from deleted where pos > ?1{chats} order by pos"
        );
        let mut st = self.con.prepare(&sql)?;
        let mut rows = st.query([pos])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(Entry {
                pos: r.get(0)?,
                noticed: r.get(1)?,
                kind: r.get(2)?,
                chat_id: r.get(3)?,
                token: sqlite::json(r.get_ref(4)?),
                event_id: r.get(5)?,
            });
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn gone(n: i64) -> Gone {
        Gone {
            kind: if n % 2 == 0 { "me" } else { "everyone" },
            chat_id: 10 + n % 3,
            token: json!(n * 1000),
            event_id: n,
        }
    }

    #[test]
    fn records_and_positions() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("1.deleted.db");
        assert!(Journal::open(&path).unwrap().is_none(), "absent: nothing created");
        append(&path, &[], 1).unwrap();
        assert!(!path.exists(), "nothing to write, nothing written");
        gap(&path, 1_000).unwrap();
        append(&path, &[gone(1), gone(2)], 2_000).unwrap();
        // a token above 2^53 stays exact
        let big = Gone { token: json!(7_293_016_430_184_920_123_i64), ..gone(3) };
        append(&path, std::slice::from_ref(&big), 3_000).unwrap();
        let j = Journal::open(&path).unwrap().unwrap();
        assert_eq!(j.last().unwrap(), 4);
        let all = j.after(0, None).unwrap();
        let kinds: Vec<&str> = all.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["gap", "everyone", "me", "everyone"]);
        assert_eq!((all[3].token.clone(), all[3].noticed, all[3].event_id), (big.token, 3_000, Some(3)));
        assert_eq!(all[0].chat_id, None);
        let only_11: Vec<i64> = j.after(0, Some(&[11])).unwrap().iter().map(|e| e.pos).collect();
        assert_eq!(only_11, [1, 2], "the gap and the deletions of chat 11");
        assert_eq!(j.after(3, None).unwrap().len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn old_and_excess_records_are_dropped() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("1.deleted.db");
        let day = 24 * 3600 * 1000;
        append(&path, &[gone(1), gone(2)], 0).unwrap();
        append(&path, &[gone(3)], 10 * day).unwrap();
        append(&path, &[gone(4)], 31 * day).unwrap();
        let j = Journal::open(&path).unwrap().unwrap();
        let left: Vec<i64> = j.after(0, None).unwrap().iter().map(|e| e.pos).collect();
        assert_eq!(left, [3, 4], "older than 30 days: dropped");
        assert_eq!(j.first_kept().unwrap(), (3, Some(10 * day)));
        drop(j);

        let many: Vec<Gone> = (0..MAX_RECORDS + 5).map(gone).collect();
        append(&path, &many, 31 * day).unwrap();
        let j = Journal::open(&path).unwrap().unwrap();
        let count: i64 = j.con.query_row("select count(*) from deleted", [], |r| r.get(0)).unwrap();
        assert_eq!(count, MAX_RECORDS);
        assert_eq!(j.last().unwrap(), 4 + MAX_RECORDS + 5);
        assert_eq!(j.first_kept().unwrap().0, j.last().unwrap() - MAX_RECORDS + 1);
        drop(j);

        // everything too old: none kept, the positions go on
        append(&path, &[gone(9)], 100 * day).unwrap();
        let j = Journal::open(&path).unwrap().unwrap();
        let last = j.last().unwrap();
        assert_eq!(j.after(0, None).unwrap().iter().map(|e| e.pos).collect::<Vec<_>>(), [last]);
        drop(j);
        let con = Connection::open(&path).unwrap();
        con.execute("delete from deleted", []).unwrap();
        drop(con);
        let j = Journal::open(&path).unwrap().unwrap();
        assert_eq!(j.first_kept().unwrap(), (last + 1, None));
    }
}
