//! Which schema a database has: 69 (Viber 27.x: Events + Messages, reactions are events) or 83, 85, 86 (Viber
//! 29.x: the message in Events, reactions in Reactions), and the parts a minimal database may lack.

use rusqlite::Connection;

use crate::base::error::Result;
use crate::base::sqlite;

/// The schemas of the account database viberdb reads (docs/en/schema.md, spec 014 FR-001).
pub const KNOWN: [i64; 4] = [69, 83, 85, 86];
/// The schemas docs/en/versions.md describes: those the Viber versions leave, read or not (spec 014
/// FR-008, 016 FR-006); `13.9.0.2` is the string schema of Viber 13.9, before the integer steps.
pub const DESCRIBED: [&str; 12] = ["13.9.0.2", "18", "40", "48", "51", "59", "60", "67", "69", "83", "85", "86"];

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
    /// 27.x: the table of calls (Events.Type 1 with a row in Calls)
    pub calls_table: bool,
    /// 27.x: Messages.StickerID (29.x keeps the number in Events.Body)
    pub sticker_column: bool,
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
            calls_table: generation == Generation::V27 && has_column(con, "main", "Calls", "EventID")?,
            sticker_column: generation == Generation::V27 && has_column(con, "main", "Messages", "StickerID")?,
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

/// The schema of a database as Viber wrote it: the last row of Versions in `db` (main, old), such as
/// `69.0.0.0` or the string schema `13.9.0.2`.
pub fn version_text(con: &Connection, db: &str) -> Option<String> {
    let sql = format!("select VersionNumber from {db}.Versions order by rowid desc limit 1");
    con.query_row(&sql, [], |r| r.get_ref(0).map(sqlite::text)).ok().map(|v| v.trim().to_string())
}

/// The schema of a database as a number (69.0.0.0 -> 69); none for a string schema such as `13.9.0.2`.
pub fn version(con: &Connection, db: &str) -> Option<i64> {
    version_text(con, db).as_deref().and_then(number)
}

/// The number of a schema `N.0.0.0` (or `N`); none for a string step of Viber (`13.9.0.2`).
pub fn number(version: &str) -> Option<i64> {
    let mut parts = version.split('.');
    let n = parts.next()?.parse().ok()?;
    parts.all(|p| p == "0").then_some(n)
}

/// The Viber that wrote last (Settings.ViberVersion).
pub fn viber_version(con: &Connection, db: &str) -> Option<String> {
    let sql = format!("select Value from {db}.Settings where Title = 'ViberVersion'");
    con.query_row(&sql, [], |r| r.get_ref(0).map(sqlite::text)).ok()
}

/// Whether the documentation describes the schema (`version_text`).
pub fn described(version: Option<&str>) -> bool {
    version.is_some_and(|v| {
        let v = number(v).map_or_else(|| v.to_string(), |n| n.to_string());
        DESCRIBED.contains(&v.as_str())
    })
}

/// Schemas with the same tables: 83, 85 and 86; None for a schema viberdb does not know.
pub fn family(schema: i64) -> Option<i64> {
    match schema {
        69 => Some(69),
        83 | 85 | 86 => Some(83),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_numbers_and_strings() {
        assert_eq!(number("69.0.0.0"), Some(69));
        assert_eq!(number("85"), Some(85));
        assert_eq!(number("13.9.0.2"), None, "a string step of Viber 13.9, not schema 13");
        assert_eq!(number("x.0.0.0"), None);
        for v in ["13.9.0.2", "18.0.0.0", "67.0.0.0", "69.0.0.0", "83.0.0.0", "85"] {
            assert!(described(Some(v)), "{v}");
        }
        assert!(described(Some("86.0.0.0")));
        for v in ["13.0.0.0", "45.0.0.0", "87.0.0.0", "17.7.1.0"] {
            assert!(!described(Some(v)), "{v}");
        }
        assert!(!described(None));
        assert!(KNOWN.iter().all(|k| DESCRIBED.contains(&k.to_string().as_str())));
    }

    /// Every described schema is in the table of versions of docs/{en,ru}/versions.md (016 FR-006, FR-007).
    #[test]
    fn the_documentation_lists_every_described_schema() {
        for page in [include_str!("../../docs/en/versions.md"), include_str!("../../docs/ru/versions.md")] {
            for v in DESCRIBED {
                let cell = if v.contains('.') { format!("| `{v}` |") } else { format!("| {v} |") };
                assert!(page.contains(&cell), "versions.md has no row of schema {v}");
            }
        }
    }
}
