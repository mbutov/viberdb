//! The history of a copy brought up to the profile in place (spec 002, research R12): the next history is
//! built in memory as `build_forgetting` builds it in a file, then only the rows that differ are written into
//! the current one, in one transaction of SQLite.

use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use super::merge::{Forget, Mode, Skip, merge};
use super::{Built, drop_skipped_in, holds, prepare};
use crate::base::error::Result;
use crate::viber::schema::columns;

/// How long the update waits for a reader of the copy; then a new generation is written instead.
const WRITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Brings the history at `path` up to the profile, `con` being a copy of its cache in memory. `starts` runs
/// before the first write into the history. None when the history cannot be updated in place and nothing was
/// written: other tables or indexes, or messages the owner deleted leave it (spec 020: a new file keeps no
/// byte of them).
pub fn update(
    con: &Connection,
    path: &Path,
    (phone, now_ms): (&str, i64),
    (forget, skip): (&Forget, &HashSet<i64>),
    starts: impl FnOnce() -> Result<()>,
) -> Result<Option<Built>> {
    con.busy_timeout(WRITE_BUSY_TIMEOUT)?;
    con.execute_batch("PRAGMA temp_store = MEMORY")?;
    prepare(con, skip)?;
    con.execute("attach database ?1 as old", [path.to_string_lossy()])?;
    let skipped = Skip { chats: Some(skip), ..Skip::default() };
    // one read transaction: the history is the same for every query of the merge
    con.execute_batch("begin")?;
    let merged = merge(con, phone, (now_ms, Mode::Previous, forget), &skipped, "")?;
    con.execute_batch("commit")?;
    if !merged.dropped.is_empty() {
        return Ok(None);
    }
    drop_skipped_in(con, skip)?;
    let Some(tables) = common_tables(con)? else { return Ok(None) };
    starts()?;
    // secure_delete: the old text of an edited message does not stay in the free space of a page
    con.execute_batch("PRAGMA old.secure_delete = ON; PRAGMA old.cache_size = -65536; begin immediate")?;
    let written = tables.iter().try_for_each(|t| write_differences(con, t));
    if let Err(e) = written.and_then(|()| Ok(con.execute_batch("commit")?)) {
        con.execute_batch("rollback")?;
        return Err(e);
    }
    con.execute_batch("detach database old")?;
    Ok(Some(Built { new_messages: merged.new_messages, ..holds(con)? }))
}

/// The tables of the two histories, the counters of AUTOINCREMENT last (inserts change them); None when their
/// tables or indexes differ, or one is a virtual table.
fn common_tables(con: &Connection) -> Result<Option<Vec<String>>> {
    let objects = |db: &str| -> Result<Vec<(String, String, String)>> {
        let mut st =
            con.prepare(&format!("select type, name, coalesce(sql, '') from {db}.sqlite_master order by 1, 2"))?;
        Ok(st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
    };
    let mine = objects("main")?;
    if mine != objects("old")? || mine.iter().any(|(_, _, sql)| sql.to_lowercase().starts_with("create virtual")) {
        return Ok(None);
    }
    let mut tables: Vec<String> = mine.into_iter().filter(|(t, _, _)| t == "table").map(|(_, n, _)| n).collect();
    tables.sort_by_key(|n| n == "sqlite_sequence");
    Ok(Some(tables))
}

/// Makes the rows of `old.<table>` those of `main.<table>` by their rowid: a row that differs or is gone is
/// deleted, then the rows missing are written. Two rows that exchange a unique value do not clash that way.
fn write_differences(con: &Connection, table: &str) -> Result<()> {
    let quoted = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
    let t = quoted(table);
    let cols: Vec<String> = columns(con, "main", table)?.iter().map(|c| quoted(c)).collect();
    // by bytes: a NOCASE column that changed only the case of a letter differs too
    let same: String = cols.iter().map(|c| format!(" and n.{c} is o.{c} collate binary")).collect();
    con.execute(
        &format!("delete from old.{t} as o where not exists (select 1 from main.{t} n where n.rowid = o.rowid{same})"),
        [],
    )?;
    let list = cols.join(", ");
    con.execute(
        &format!(
            "insert into old.{t} (rowid, {list}) select n.rowid, {} from main.{t} n
              where not exists (select 1 from old.{t} o where o.rowid = n.rowid)",
            cols.iter().map(|c| format!("n.{c}")).collect::<Vec<_>>().join(", ")
        ),
        [],
    )?;
    Ok(())
}
