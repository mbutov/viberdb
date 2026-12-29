//! The checks of a file for Viber before it is given (spec 023 FR-008).

use std::hash::{DefaultHasher, Hash, Hasher};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension};

use super::strings;
use crate::base::error::{Result, fail};
use crate::viber::restore as sql;

/// The rows of a table of the profile: the first and the last rowid, and the digest of what is between them.
struct Rows {
    table: String,
    ends: (i64, i64),
    digest: (u64, u64),
}

/// The database of the profile as it was.
pub(super) struct Guard {
    rows: Vec<Rows>,
    /// rows with a broken foreign key; None when SQLite cannot check them (an old schema)
    broken_keys: Option<usize>,
    lost: i64,
}

impl Guard {
    pub(super) fn of(con: &Connection) -> Result<Guard> {
        let mut rows = Vec::new();
        for table in strings(con, sql::TABLES)? {
            let ends = con
                .query_row(&format!("select min(rowid), max(rowid) from main.\"{table}\""), [], |r| {
                    Ok(r.get::<_, Option<i64>>(0)?.zip(r.get(1)?))
                })
                .optional()?
                .flatten();
            if let Some(ends) = ends {
                rows.push(Rows { digest: digest(con, &table, ends)?, table, ends });
            }
        }
        Ok(Guard { rows, broken_keys: broken_keys(con), lost: lost(con)?.0 })
    }

    /// Every row of the profile is as it was; what was added is outside of its rowids.
    pub(super) fn unchanged(&self, con: &Connection) -> Result<()> {
        for r in &self.rows {
            if digest(con, &r.table, r.ends)? != r.digest {
                return fail(format!("rows of the profile in {} would change; no file was written", r.table));
            }
        }
        Ok(())
    }

    #[allow(clippy::unused_self, reason = "one of the checks")]
    pub(super) fn no_message_twice(&self, con: &Connection) -> Result<()> {
        match con.query_row(sql::TWICE, [], |r| r.get::<_, i64>(0))? {
            0 => Ok(()),
            n => fail(format!("{n} messages would be there twice; no file was written")),
        }
    }

    /// The whole database, its triggers back: integrity, keys no worse than they were, no message without a chat.
    pub(super) fn sound(&self, con: &Connection) -> Result<()> {
        let said: String = con.query_row("pragma main.integrity_check", [], |r| r.get(0))?;
        if said != "ok" {
            return fail(format!("the check of the database failed ({said}); no file was written"));
        }
        if let (Some(before), Some(now)) = (self.broken_keys, broken_keys(con))
            && now > before
        {
            return fail(format!("{} rows would name rows that are not there; no file was written", now - before));
        }
        if lost(con)?.0 > self.lost {
            return fail("messages would be without their chat; no file was written");
        }
        Ok(())
    }
}

/// Messages without a chat, and all of them.
pub(super) fn lost(con: &Connection) -> Result<(i64, i64)> {
    Ok(con.query_row(sql::LOST_AND_ALL, [], |r| Ok((r.get(0)?, r.get(1)?)))?)
}

fn broken_keys(con: &Connection) -> Option<usize> {
    let mut st = con.prepare("pragma main.foreign_key_check").ok()?;
    let mut rows = st.query([]).ok()?;
    let mut n = 0;
    while rows.next().ok()?.is_some() {
        n += 1;
    }
    Some(n)
}

/// How many rows a table has from rowid to rowid, and the digest of their values.
fn digest(con: &Connection, table: &str, (from, to): (i64, i64)) -> Result<(u64, u64)> {
    let mut st =
        con.prepare(&format!("select rowid, * from main.\"{table}\" where rowid between ?1 and ?2 order by rowid"))?;
    let width = st.column_count();
    let mut rows = st.query([from, to])?;
    let (mut n, mut h) = (0, DefaultHasher::new());
    while let Some(r) = rows.next()? {
        n += 1;
        for i in 0..width {
            match r.get_ref(i)? {
                ValueRef::Null => 0u8.hash(&mut h),
                ValueRef::Integer(v) => (1u8, v).hash(&mut h),
                ValueRef::Real(v) => (2u8, v.to_bits()).hash(&mut h),
                ValueRef::Text(v) => (3u8, v).hash(&mut h),
                ValueRef::Blob(v) => (4u8, v).hash(&mut h),
            }
        }
    }
    Ok((n, h.finish()))
}
