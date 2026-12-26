//! Which schema a database has: 69 (Viber 27.x: Events + Messages, reactions are events) or 83, 85, 86 (Viber
//! 29.x: the message in Events, reactions in Reactions), and the parts a minimal database may lack.

use rusqlite::Connection;

use crate::base::error::Result;
use crate::base::sqlite;

/// The schemas docs/en/versions.md describes and viberdb reads: those the Viber versions leave (spec 014
/// FR-008, 016 FR-001, FR-006); `13.4.0.0`, `13.9.0.2`, `17.7.1.0` are string schemas (Linux 13.3, Windows
/// 13.9, Linux 18.2), before the integer steps.
pub const DESCRIBED: [&str; 16] =
    ["13.4.0.0", "13.9.0.2", "17.7.1.0", "18", "40", "45", "48", "51", "52", "59", "60", "67", "69", "83", "85", "86"];

/// The newest schema viberdb knows; a newer one is kept aside by the backup (spec 002).
pub fn newest() -> i64 {
    DESCRIBED.iter().filter_map(|v| number(v)).max().unwrap_or(0)
}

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
    /// ChatInfo.PGType (a community or a channel)
    pub chat_kind: bool,
    /// the flag of a message: Messages.Flag (27.x), Events.MessageFlag (29.x)
    pub message_flag: bool,
    /// the client flag of a message: Messages.ClientFlag (27.x), Events.ClientFlag (29.x)
    pub client_flag: bool,
    /// 27.x: the table of calls (Events.Type 1 with a row in Calls)
    pub calls_table: bool,
    /// 27.x: Messages.StickerID (29.x keeps the number in Events.Body)
    pub sticker_column: bool,
    /// the duration of a call: Events.Duration (29.x), Calls.Duration (27.x)
    pub call_duration: bool,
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
            chat_kind: has_column(con, "main", "ChatInfo", "PGType")?,
            message_flag: has_column(con, "main", table, flag)?,
            client_flag: has_column(con, "main", table, "ClientFlag")?,
            calls_table: generation == Generation::V27 && has_column(con, "main", "Calls", "EventID")?,
            sticker_column: generation == Generation::V27 && has_column(con, "main", "Messages", "StickerID")?,
            call_duration: match generation {
                Generation::V27 => has_column(con, "main", "Calls", "Duration")?,
                Generation::V29 => has_column(con, "main", "Events", "Duration")?,
            },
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

/// The schema of a database as a number (69.0.0.0 -> 69), a string schema by its place among the steps
/// (`13.9.0.2` -> 13, see `rank`).
pub fn version(con: &Connection, db: &str) -> Option<i64> {
    version_text(con, db).as_deref().and_then(rank)
}

/// The place of a schema among the steps of Viber: the number of an integer step; for a string step
/// (`3.1.0.0` .. `17.7.1.0`, before the integer steps that start at 18) its first number, so that the
/// order holds (`13.9.0.2` -> 13).
pub fn rank(version: &str) -> Option<i64> {
    number(version).or_else(|| {
        let parts: Vec<i64> = version.split('.').map(str::parse).collect::<std::result::Result<_, _>>().ok()?;
        parts.first().copied().filter(|&n| n < 18 && parts.len() == 4)
    })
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

/// Schemas with the same tables of the history (as `rank`): Viber 13.9 to 27.x (13.9.0.2 up to 69: the
/// steps between change other tables and columns viberdb does not need, docs/en/versions.md) and 29.x
/// (83, 85, 86); None for a schema viberdb does not know (70-82 are steps no release stopped at).
pub fn family(schema: i64) -> Option<i64> {
    match schema {
        13..=69 => Some(69),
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
        for v in ["13.0.0.0", "46.0.0.0", "87.0.0.0", "17.7.0.0"] {
            assert!(!described(Some(v)), "{v}");
        }
        assert!(!described(None));
        assert_eq!(newest(), 86);
    }

    #[test]
    fn ranks_and_families_of_the_steps() {
        for (v, r) in [("13.9.0.2", Some(13)), ("17.7.1.0", Some(17)), ("18.0.0.0", Some(18)), ("69.0.0.0", Some(69))] {
            assert_eq!(rank(v), r, "{v}");
        }
        for v in ["18.1.0.0", "x.1.0.0", "13.9", ""] {
            assert_eq!(rank(v), None, "{v}");
        }
        for v in DESCRIBED {
            assert!(rank(v).and_then(family).is_some(), "{v} has a family");
        }
        assert_eq!((family(13), family(45), family(69), family(83)), (Some(69), Some(69), Some(69), Some(83)));
        assert_eq!((family(12), family(70), family(82), family(87)), (None, None, None, None));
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
