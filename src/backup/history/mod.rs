//! The history of an account in a backup copy (spec 002, research R2, R4 - R6): a page copy of the cache
//! of the account, turned into the history of the copy. Viber's triggers are dropped (the copy is not a
//! Viber database, and they would change other tables while rows are carried over), the tables of
//! viberdb are added, and the rows of the previous history that the profile no longer has are carried
//! over.

mod carry;
mod in_place;
mod merge;
mod messages;
pub mod restore;
mod sides;
#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;

pub use self::in_place::update;
pub use self::merge::Forget;
use self::merge::{Mode, Skip, merge};
use self::messages::count_messages;
use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::merge as sql;
use crate::viber::schema::{columns, family, version as schema_version, viber_version};

/// Version of the rules that build a history; a history of other rules is built again. 2: a history translated
/// from an older schema has the indexes of its messages.
pub const FORMAT: i64 = 2;

/// The tables of viberdb in a history (docs/en/schema.md, "viberdb tables").
const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS ViberdbDeleted (
        EventID INTEGER PRIMARY KEY, Token INTEGER, Noticed INTEGER NOT NULL, DeletedFor TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS ViberdbOrigin (
        EventID INTEGER PRIMARY KEY, Token INTEGER, Schema INTEGER, Profile INTEGER NOT NULL DEFAULT 1,
        Source TEXT);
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
    /// tokens of the messages the owner deleted that left the history (spec 020)
    pub dropped: Vec<i64>,
}

/// The schema and the Viber version of a database file.
pub fn describe(path: &Path) -> Result<(Option<i64>, Option<String>)> {
    let con = sqlite::open_ro(path)?;
    Ok((schema_version(&con, "main"), viber_version(&con, "main")))
}

/// Every message of the history (schema 83) as translated by viberdb from `schema`, unless it has an
/// origin already.
fn mark_translated(con: &Connection, schema: Option<i64>) -> Result<()> {
    con.execute(sql::MARK_TRANSLATED, [schema])?;
    Ok(())
}

/// The tables of viberdb in `main`, with the column `ViberdbOrigin.Source` (spec 021) added to a history made
/// before it.
fn viberdb_tables(con: &Connection) -> Result<()> {
    con.execute_batch(TABLES)?;
    if !crate::viber::schema::has_column(con, "main", "ViberdbOrigin", "Source")? {
        con.execute_batch("ALTER TABLE main.ViberdbOrigin ADD COLUMN Source TEXT")?;
    }
    Ok(())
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

fn has_table(con: &Connection, db: &str, table: &str) -> Result<bool> {
    Ok(!columns(con, db, table)?.is_empty())
}

/// The integers of the first column of a query.
fn ids(con: &Connection, sql: &str) -> Result<HashSet<i64>> {
    let mut st = con.prepare(sql)?;
    let mut rows = st.query([])?;
    let mut out = HashSet::new();
    while let Some(r) = rows.next()? {
        if let Some(i) = sqlite::json(r.get_ref(0)?).as_i64() {
            out.insert(i);
        }
    }
    Ok(out)
}

/// Gives out ids for rows carried over whose own id is taken: negative ones, which Viber never uses
/// (its ids are AUTOINCREMENT), so they stay the same from run to run.
struct Ids {
    used: HashSet<i64>,
    next: i64,
    /// a file for Viber (spec 023): only new ids, each above the last one, as Viber gives them
    above: bool,
}

impl Ids {
    fn new(used: HashSet<i64>) -> Ids {
        let next = used.iter().copied().min().unwrap_or(0).min(0) - 1;
        Ids { used, next, above: false }
    }

    /// Ids after `last`, the last one Viber gave.
    fn above(last: i64) -> Ids {
        Ids { used: HashSet::new(), next: last, above: true }
    }

    /// `own` when it is free, else a new negative id; always the next one of `above`.
    fn take(&mut self, own: i64) -> i64 {
        if self.above {
            self.next += 1;
            return self.next;
        }
        let id = if self.used.contains(&own) {
            while self.used.contains(&self.next) {
                self.next -= 1;
            }
            self.next
        } else {
            own
        };
        self.used.insert(id);
        id
    }
}

/// A number of rows as the i64 of the records.
fn count_of(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// How the previous history meets the profile when their schemas differ (research R10).
enum Meeting {
    /// the same schema, or two of the same tables
    Same,
    /// the profile is older: it is translated up to the history
    ProfileUp,
    /// the history is older: a copy of it is translated up to the profile
    HistoryUp,
}

fn meeting(profile: Option<i64>, history: Option<i64>) -> Result<Meeting> {
    if profile == history {
        return Ok(Meeting::Same);
    }
    match (profile.and_then(family), history.and_then(family)) {
        (Some(p), Some(h)) if p == h => Ok(Meeting::Same),
        (Some(p), Some(h)) if p < h => Ok(Meeting::ProfileUp),
        (Some(_), Some(_)) => Ok(Meeting::HistoryUp),
        _ => crate::base::error::fail(format!(
            "the profile has database schema {} and the backup {}: viberdb cannot bring them together",
            profile.map_or("unknown".into(), |s| s.to_string()),
            history.map_or("unknown".into(), |s| s.to_string())
        )),
    }
}

/// Turns `work`, a page copy of the cache of the account `phone`, into the history of the copy, with the
/// previous history `old` (if any) carried over; `now_ms` is the time deletions are noticed at. When the
/// schemas differ, the older side is translated first; the history never goes to an older schema.
#[cfg(test)]
pub fn build(work: &Path, old: Option<&Path>, phone: &str, now_ms: i64) -> Result<Built> {
    build_forgetting(work, old, phone, now_ms, (&Forget::Nothing, &HashSet::new()))
}

/// The page copy `con` made ready to be a history: no foreign keys (as Viber; the bundled SQLite turns
/// them on, and rows are carried over in any order, so a cascade must not delete anything), no triggers, the
/// tables of viberdb, without the messages of the chats of `skip` (spec 021).
fn prepare(con: &Connection, skip: &HashSet<i64>) -> Result<()> {
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    drop_triggers(con)?;
    viberdb_tables(con)?;
    strip(con, skip)
}

/// `build`, with the deletions of the owner leaving the history where `forget` says (spec 020), and without
/// the messages of the chats of the profile in `skip` (spec 021): the messages of those chats the previous
/// history has are carried over as they were. Their records stay for the sources; `drop_skipped` removes those
/// left without messages.
pub fn build_forgetting(
    work: &Path,
    old: Option<&Path>,
    phone: &str,
    now_ms: i64,
    (forget, skip): (&Forget, &HashSet<i64>),
) -> Result<Built> {
    let con = Connection::open(work)?;
    prepare(&con, skip)?;
    let mut dropped = Vec::new();
    let mut new_messages = count_messages(&con, "main")?;
    if let Some(old) = old {
        let profile = schema_version(&con, "main");
        let history = describe(old)?.0;
        let how = meeting(profile, history)?;
        let mut source = old.to_path_buf();
        if let Meeting::ProfileUp = how {
            crate::viber::migrate::to_83(&con)?;
            mark_translated(&con, profile)?;
        }
        if let Meeting::HistoryUp = how {
            // the previous history itself stays as it is (it is kept aside, FR-025)
            source = work.with_extension("previous.part");
            std::fs::copy(old, &source).map_err(|e| format!("{}: {e}", source.display()))?;
            let c = Connection::open(&source)?;
            c.execute_batch(TABLES)?;
            sql::link_likes(&c)?;
            crate::viber::migrate::to_83(&c)?;
            mark_translated(&c, history)?;
        }
        con.execute("attach database ?1 as old", [source.to_string_lossy()])?;
        con.execute_batch("begin")?;
        let skipped = Skip { chats: Some(skip), ..Skip::default() };
        let merged = merge(&con, phone, (now_ms, Mode::Previous, forget), &skipped, "").and_then(|m| {
            dropped = m.dropped;
            let n = m.new_messages;
            if let Meeting::ProfileUp = how {
                keep_indexes(&con)?;
            }
            if profile.and_then(family) == history.and_then(family) && profile < history {
                // the same tables, an older schema: the history keeps the newer one
                con.execute_batch(sql::KEEP_VERSIONS)?;
            }
            Ok(n)
        });
        match merged {
            Ok(n) => {
                new_messages = n;
                con.execute_batch("commit")?;
            }
            Err(e) => {
                let _ = con.execute_batch("rollback");
                return Err(e);
            }
        }
        con.execute_batch("detach database old")?;
        if source != old {
            let _ = std::fs::remove_file(&source);
        }
    }
    Ok(Built { new_messages, dropped, ..holds(&con)? })
}

/// `add_source_filtered` without a chat filter.
#[cfg(test)]
pub fn add_source(history: &Path, source: &Path, phone: &str, now_ms: i64) -> Result<Added> {
    let none = crate::backup::filter::ChatFilter::default();
    add_source_filtered(history, source, phone, now_ms, (&HashSet::new(), &none, "the source"))
}

/// What adding a source to a history did (spec 004).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// messages the source brought
    pub messages: i64,
    /// messages in the history after it
    pub total: i64,
    /// messages whose time in the source is more than a minute away from the history: (token, seconds)
    pub apart: Vec<(i64, i64)>,
    /// the schema of the history after it (a newer source translates the history up)
    pub schema: Option<i64>,
}

/// A history of an account only the added sources have (004 FR-004), at `part` (a copy of the history of
/// one source): its tables for viberdb, every message as not seen in a profile, and as brought by `source`
/// (as given to `--add`; spec 021 FR-012) when it is a new history. Returns what it holds.
pub fn start_from_source(part: &Path, source: Option<&str>) -> Result<Built> {
    let con = Connection::open(part)?;
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    viberdb_tables(&con)?;
    con.execute_batch(sql::MARK_UNSEEN)?;
    if let Some(s) = source {
        con.execute("update ViberdbOrigin set Source = ?1 where Source is null", [s])?;
    }
    holds(&con)
}

/// What the history of `con` holds; no message is new.
fn holds(con: &Connection) -> Result<Built> {
    Ok(Built {
        messages: count_messages(con, "main")?,
        new_messages: 0,
        deleted: count(con, "select count(*) from ViberdbDeleted")?,
        schema: schema_version(con, "main"),
        viber_version: viber_version(con, "main"),
        dropped: Vec::new(),
    })
}

/// What the history at `path` holds (a history of viberdb).
pub fn holding(path: &Path) -> Result<Built> {
    holds(&Connection::open(path)?)
}

/// Merges the history of the same account from `source` (a history of a backup copy, spec 004) into
/// `history`, a history being built: what the source has and the history lacks is carried over as not seen
/// in the profile; nothing is marked deleted for its absence from the source (FR-007, FR-023). A source of
/// an older schema is translated up in a temporary copy; for a newer one the history itself is translated up
/// first (004 edge cases, 002 FR-026: the copy keeps the newest schema; the caller keeps the previous history
/// aside, FR-025).
///
/// The filter of the copy (spec 021 FR-005): the chats of the history in `skip` take nothing from the
/// source, nor do the chats only the source has that `filter` does not take by kind or name.
pub fn add_source_filtered(
    history: &Path,
    source: &Path,
    phone: &str,
    now_ms: i64,
    (skip, filter, label): (&HashSet<i64>, &crate::backup::filter::ChatFilter, &str),
) -> Result<Added> {
    let con = Connection::open(history)?;
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    viberdb_tables(&con)?;
    let mine = schema_version(&con, "main");
    let theirs = describe(source)?.0;
    let mut attached = source.to_path_buf();
    match meeting(theirs, mine)? {
        Meeting::Same => {}
        Meeting::ProfileUp => {
            // the source is older: translated in a copy, the source itself is never written
            attached = history.with_extension("source.part");
            crate::base::sqlite::copy_file(source, &attached)?;
            let c = Connection::open(&attached)?;
            c.execute_batch(TABLES)?;
            sql::link_likes(&c)?;
            crate::viber::migrate::to_83(&c)?;
            mark_translated(&c, theirs)?;
        }
        Meeting::HistoryUp => {
            // the source is newer: the history being built goes up to it, the source stays as it is
            sql::link_likes(&con)?;
            crate::viber::migrate::to_83(&con)?;
            mark_translated(&con, mine)?;
        }
    }
    let rejected = filter.skipped(&crate::history::Data::open(&attached, Some(phone))?, false, |_| ())?;
    let skipped = Skip { chats: Some(skip), rejected };
    con.execute("attach database ?1 as old", [attached.to_string_lossy()])?;
    con.execute_batch("begin")?;
    let (messages, apart) = match merge(&con, phone, (now_ms, Mode::Source, &Forget::Nothing), &skipped, label) {
        Ok(m) => {
            con.execute_batch("commit")?;
            (m.carried, m.apart)
        }
        Err(e) => {
            let _ = con.execute_batch("rollback");
            let _ = con.execute_batch("detach database old");
            return Err(e);
        }
    };
    con.execute_batch("detach database old")?;
    if attached != source {
        let _ = std::fs::remove_file(&attached);
    }
    let total = count_messages(&con, "main")?;
    Ok(Added { messages, total, apart, schema: schema_version(&con, "main") })
}

/// The ids of `ids` as the temporary table `temp.<name>(id)`.
fn temp_ids(con: &Connection, name: &str, ids: &HashSet<i64>) -> Result<()> {
    con.execute_batch(&format!("drop table if exists temp.{name}; create temp table {name}(id INTEGER PRIMARY KEY);"))?;
    let mut st = con.prepare(&format!("insert or ignore into temp.{name} values (?1)"))?;
    for id in ids {
        st.execute([id])?;
    }
    Ok(())
}

/// The messages of the chats `chats` out of the history `con` (spec 021): their events and every row that
/// refers to them, and the rows of other tables that name those chats; the records of the chats and their
/// members stay.
pub fn strip(con: &Connection, chats: &HashSet<i64>) -> Result<()> {
    if chats.is_empty() {
        return Ok(());
    }
    temp_ids(con, "vdb_skip", chats)?;
    sql::strip_chats(con)?;
    con.execute_batch("drop table temp.vdb_skip")?;
    Ok(())
}

/// The chats `chats` out of the history `con` with everything of them: messages, events, record, members,
/// journal of members (spec 021 FR-010).
pub fn remove_chats(con: &Connection, chats: &HashSet<i64>) -> Result<()> {
    if chats.is_empty() {
        return Ok(());
    }
    temp_ids(con, "vdb_skip", chats)?;
    sql::strip_chats(con)?;
    sql::drop_empty_chats(con)?;
    con.execute_batch("drop table temp.vdb_skip")?;
    Ok(())
}

/// The chats of `skip` that the history at `path` keeps no message of: out, with their members and the
/// metadata Viber keeps by their token (spec 021 FR-004: a chat the filter skips is not in a copy that never
/// had it).
pub fn drop_skipped(path: &Path, skip: &HashSet<i64>) -> Result<()> {
    if skip.is_empty() {
        return Ok(());
    }
    let con = Connection::open(path)?;
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    drop_skipped_in(&con, skip)
}

/// `drop_skipped` on an open history.
fn drop_skipped_in(con: &Connection, skip: &HashSet<i64>) -> Result<()> {
    if skip.is_empty() {
        return Ok(());
    }
    temp_ids(con, "vdb_skip", skip)?;
    sql::drop_empty_chats(con)?;
    con.execute_batch("drop table temp.vdb_skip")?;
    Ok(())
}

/// The sources (as given to `backup --add`) the history at `path` has messages from that no profile showed
/// (spec 021 FR-012); none for a history made before viberdb recorded them.
pub fn origins(path: &Path) -> Result<Vec<String>> {
    let con = crate::base::sqlite::open_ro(path)?;
    if !crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Source")? {
        return Ok(Vec::new());
    }
    let mut st = con.prepare(
        "select distinct Source from ViberdbOrigin where Source is not null and Profile = 0 order by Source",
    )?;
    let out = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(out)
}

/// The tokens of the messages of the history at `path`.
pub fn tokens(path: &Path) -> Result<HashSet<i64>> {
    let con = Connection::open(path)?;
    let mut st = con.prepare(sql::EVENT_TOKENS)?;
    let tokens = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(tokens)
}

/// The indexes of the previous history on the tables a translation made anew (a profile older than the
/// copy); one that cannot be made is left out.
fn keep_indexes(con: &Connection) -> Result<()> {
    let sql: Vec<String> = {
        let mut st = con.prepare(sql::OLD_INDEXES)?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for s in sql {
        let _ = con.execute_batch(&s);
    }
    Ok(())
}
