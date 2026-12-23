//! Which schema a database has: 69 (Viber 27.x: Events + Messages, reactions are events) or 83, 85 (Viber
//! 29.x: the message in Events, reactions in Reactions), and the parts a minimal database may lack.

use rusqlite::Connection;

use crate::base::error::Result;
use crate::base::sqlite;

/// The schemas of the account database docs/en/schema.md describes (spec 014 FR-001, FR-008).
pub const KNOWN: [i64; 3] = [69, 83, 85];

/// The tables of Viber 27.x (schema 69) or 29.x (83, 85 and newer with the same tables), told by
/// `Events.MessageType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Generation {
    V27,
    V29,
}

/// The layout of the history tables of a database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub generation: Generation,
    /// 29.x: the table of reactions (a minimal database may lack it)
    pub reactions_table: bool,
    /// ChatInfo.Flags (the bit of a group)
    pub chat_flags: bool,
    /// the flag of a message: Messages.Flag (27.x), Events.MessageFlag (29.x)
    pub message_flag: bool,
    /// the client flag of a message: Messages.ClientFlag (27.x), Events.ClientFlag (29.x)
    pub client_flag: bool,
}

impl Generation {
    /// The tables of the attached database `db` (main, old).
    pub fn of(con: &Connection, db: &str) -> Result<Generation> {
        Ok(if has_column(con, db, "Events", "MessageType")? { Generation::V29 } else { Generation::V27 })
    }
}

impl Layout {
    pub fn detect(con: &Connection) -> Result<Layout> {
        let generation = Generation::of(con, "main")?;
        let (table, flag) = match generation {
            Generation::V27 => ("Messages", "Flag"),
            Generation::V29 => ("Events", "MessageFlag"),
        };
        Ok(Layout {
            generation,
            reactions_table: generation == Generation::V29 && has_column(con, "main", "Reactions", "ReactionID")?,
            chat_flags: has_column(con, "main", "ChatInfo", "Flags")?,
            message_flag: has_column(con, "main", table, flag)?,
            client_flag: has_column(con, "main", table, "ClientFlag")?,
        })
    }
}

/// The columns of `table` in the attached database `db` (main, old); none when there is no such table.
pub fn columns(con: &Connection, db: &str, table: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(&format!("pragma {db}.table_info(\"{table}\")"))?;
    let names = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names)
}

pub fn has_column(con: &Connection, db: &str, table: &str, column: &str) -> Result<bool> {
    Ok(columns(con, db, table)?.iter().any(|c| c == column))
}

/// The schema of a database (the last row of Versions, 69.0.0.0 -> 69) in `db` (main, old).
pub fn version(con: &Connection, db: &str) -> Option<i64> {
    let sql = format!("select VersionNumber from {db}.Versions order by rowid desc limit 1");
    let v = con.query_row(&sql, [], |r| r.get_ref(0).map(sqlite::text)).ok()?;
    v.split('.').next().and_then(|n| n.trim().parse().ok())
}

/// The Viber that wrote last (Settings.ViberVersion).
pub fn viber_version(con: &Connection, db: &str) -> Option<String> {
    let sql = format!("select Value from {db}.Settings where Title = 'ViberVersion'");
    con.query_row(&sql, [], |r| r.get_ref(0).map(sqlite::text)).ok()
}

/// Whether docs/en/schema.md describes the schema.
pub fn described(version: Option<i64>) -> bool {
    version.is_some_and(|v| KNOWN.contains(&v))
}

/// Schemas with the same tables: 83 and 85; None for a schema viberdb does not know.
pub fn family(schema: i64) -> Option<i64> {
    match schema {
        69 => Some(69),
        83 | 85 => Some(83),
        _ => None,
    }
}
