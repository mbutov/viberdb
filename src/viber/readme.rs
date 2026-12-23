//! The lines of README.txt of a backup copy (`backup/manifest.rs`) that name Viber's tables, as words or in
//! SQL: they are here, so that no other layer names them (tests/architecture.rs).

/// The line on the messages deleted in Viber (`Messages` is a word here, the check cannot tell).
pub const DELETED: &str = "Messages deleted in Viber stay, marked in the table ViberdbDeleted.";

/// A query over a history for `sqlite3` (indented as an example), and the table 27.x keeps the text in.
pub const QUERY: &str =
    "    select datetime(TimeStamp/1000, 'unixepoch', 'localtime'), Body from Events order by TimeStamp;
(Viber 27.x keeps the text in the table Messages, joined by EventID.)";
