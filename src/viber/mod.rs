//! What viberdb knows of the database of Viber: the schemas 69, 83, 85 and 86 and how to tell them apart, the
//! names of tables and columns, the codes, SQL over them, the translation of a history from 69 to 83, and
//! what the backup copy asks of the tables (`merge`) and says of them (`readme`).
//! The rest of the program uses the normalized subqueries of `sql` and does not see which schema it reads.
//! A new schema starts here, with its synthetic history (tests/support/history.rs) and golden outputs.

pub mod codes;
pub mod merge;
pub mod migrate;
pub mod readme;
pub mod restore;
pub mod schema;
pub mod sql;
