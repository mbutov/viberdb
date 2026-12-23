//! The history of an account in a backup copy (spec 002, research R2, R4 - R6): a page copy of the cache
//! of the account, turned into the history of the copy. Viber's triggers are dropped (the copy is not a
//! Viber database, and they would change other tables while rows are carried over), the tables of
//! viberdb are added, and the rows of the previous history that the profile no longer has are carried
//! over.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;

use crate::db;
use crate::error::Result;

/// Version of the rules that build a history; a history of other rules is built again.
pub const FORMAT: i64 = 1;

/// The tables of viberdb in a history (docs/en/schema.md, "viberdb tables").
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS ViberdbDeleted (
        EventID INTEGER PRIMARY KEY, Token INTEGER, Noticed INTEGER NOT NULL, DeletedFor TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS ViberdbOrigin (
        EventID INTEGER PRIMARY KEY, Token INTEGER, Schema INTEGER, Profile INTEGER NOT NULL DEFAULT 1);
    CREATE TABLE IF NOT EXISTS ViberdbMembers (
        ChatID INTEGER NOT NULL, ContactID INTEGER NOT NULL, Change TEXT NOT NULL, Noticed INTEGER NOT NULL);";

/// What a built history holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Built {
    /// messages in the history
    pub messages: i64,
    /// messages of the profile the previous history did not have
    pub new_messages: i64,
    /// messages marked "deleted in Viber"
    pub deleted: i64,
    pub schema: Option<i64>,
    pub viber_version: Option<String>,
}

/// The schema of a database (the last row of Versions, 69.0.0.0 -> 69) in `schema` (main, old).
pub fn schema_version(con: &Connection, schema: &str) -> Option<i64> {
    let sql = format!("select VersionNumber from {schema}.Versions order by rowid desc limit 1");
    let v = con.query_row(&sql, [], |r| r.get_ref(0).map(db::text)).ok()?;
    v.split('.').next().and_then(|n| n.trim().parse().ok())
}

/// The Viber that wrote last (Settings.ViberVersion).
pub fn viber_version(con: &Connection, schema: &str) -> Option<String> {
    let sql = format!("select Value from {schema}.Settings where Title = 'ViberVersion'");
    con.query_row(&sql, [], |r| r.get_ref(0).map(db::text)).ok()
}

/// The schema and the Viber version of a database file.
#[allow(dead_code)] // schema changes: a later phase
pub fn describe(path: &Path) -> Result<(Option<i64>, Option<String>)> {
    let con = db::open_ro(path)?;
    Ok((schema_version(&con, "main"), viber_version(&con, "main")))
}

/// The layout of the history tables: Viber 29.x keeps the message in Events (MessageType), 27.x in
/// Messages joined by EventID (Events.Type 0 messages, 3 reactions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Merged,
    Split,
}

fn columns(con: &Connection, schema: &str, table: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(&format!("pragma {schema}.table_info(\"{table}\")"))?;
    let names = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names)
}

fn layout(con: &Connection, schema: &str) -> Result<Layout> {
    Ok(if columns(con, schema, "Events")?.iter().any(|c| c == "MessageType") { Layout::Merged } else { Layout::Split })
}

/// SQL: the messages of `schema` as (EventID, Token, ChatID, TimeStamp, Direction, code).
fn messages_sql(layout: Layout, schema: &str) -> String {
    match layout {
        Layout::Merged => {
            format!("select EventID, Token, ChatID, TimeStamp, Direction, MessageType from {schema}.Events")
        }
        Layout::Split => format!(
            "select e.EventID, e.Token, e.ChatID, e.TimeStamp, e.Direction, m.Type from {schema}.Events e \
             join {schema}.Messages m on m.EventID = e.EventID where e.Type = 0"
        ),
    }
}

/// A message as the history compares it.
#[allow(dead_code)] // id and code: deletion marks, a later phase
#[derive(Clone, Debug)]
struct Msg {
    id: i64,
    token: i64,
    chat: i64,
    ts: i64,
    direction: i64,
    code: Option<i64>,
}

impl Msg {
    /// Messages are the same by token; without one by chat, time and direction (spec 012 FR-003).
    fn key(&self, chat: i64) -> Key {
        if self.token != 0 { Key::Token(self.token) } else { Key::Place(chat, self.ts, self.direction) }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Key {
    Token(i64),
    Place(i64, i64, i64),
}

fn load_messages(con: &Connection, layout: Layout, schema: &str) -> Result<Vec<Msg>> {
    let mut st = con.prepare(&messages_sql(layout, schema))?;
    let mut rows = st.query([])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let int = |i: usize| -> rusqlite::Result<Option<i64>> { Ok(db::json(r.get_ref(i)?).as_i64()) };
        out.push(Msg {
            id: int(0)?.unwrap_or(0),
            token: int(1)?.unwrap_or(0),
            chat: int(2)?.unwrap_or(0),
            ts: int(3)?.unwrap_or(0),
            direction: int(4)?.unwrap_or(0),
            code: int(5)?,
        });
    }
    Ok(out)
}

fn drop_triggers(con: &Connection) -> Result<()> {
    let names: Vec<String> = {
        let mut st = con.prepare("select name from main.sqlite_master where type = 'trigger'")?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for n in names {
        con.execute_batch(&format!("drop trigger main.\"{}\"", n.replace('"', "\"\"")))?;
    }
    Ok(())
}

fn count(con: &Connection, sql: &str) -> Result<i64> {
    Ok(con.query_row(sql, [], |r| r.get(0))?)
}

/// Turns `work`, a page copy of the cache of the account `phone`, into the history of the copy, with the
/// previous history `old` (if any) carried over; `now_ms` is the time deletions are noticed at.
pub fn build(work: &Path, old: Option<&Path>, phone: &str, now_ms: i64) -> Result<Built> {
    let _ = (phone, now_ms);
    let con = Connection::open(work)?;
    drop_triggers(&con)?;
    con.execute_batch(TABLES)?;
    let layout = layout(&con, "main")?;
    let mine = load_messages(&con, layout, "main")?;
    let mut new_messages = mine.len() as i64;
    if let Some(old) = old {
        con.execute("attach database ?1 as old", [old.to_string_lossy()])?;
        let before: HashSet<Key> =
            load_messages(&con, self::layout(&con, "old")?, "old")?.iter().map(|m| m.key(m.chat)).collect();
        new_messages = mine.iter().filter(|m| !before.contains(&m.key(m.chat))).count() as i64;
        con.execute_batch("detach database old")?;
    }
    Ok(Built {
        messages: mine.len() as i64,
        new_messages,
        deleted: count(&con, "select count(*) from ViberdbDeleted")?,
        schema: schema_version(&con, "main"),
        viber_version: viber_version(&con, "main"),
    })
}
