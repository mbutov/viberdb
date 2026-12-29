//! What a file for Viber (spec 023, `backup/history/restore/`) asks of Viber's tables. `main` is the database of
//! the profile being filled, `old` the history of the copy. The temporary tables `vdb_events`, `vdb_chats` and
//! the others `(old, new)` say what is added.

use rusqlite::Connection;

use super::merge::{Table, carried, tables_with};
use super::schema::{Generation, columns, has_column};
use crate::base::error::Result;

/// The states of an own message Viber still has to send (docs/en/codes.md, "Message status"), and the state it
/// gives itself to those it no longer sends.
const UNSENT: &str = "(128, 132, 134)";
const SENT: i64 = 129;

/// The tables a file for Viber takes rows of the copy into: those of a merge, with ids of Viber's own kind.
pub fn tables(generation: Generation) -> Vec<Table> {
    carried(generation)
        .into_iter()
        .map(|t| Table { nameless: false, ignore: t.ignore || t.name == "ChatRelation", ..t })
        .collect()
}

/// The statements that make the triggers of `main`.
pub const TRIGGERS: &str = "select sql from main.sqlite_master where type = 'trigger' and sql is not null";

/// The tables of `main`, without those of SQLite.
pub const TABLES: &str = "select name from main.sqlite_master where type = 'table' and name not like 'sqlite~_%' \
     escape '~' and sql not like '%WITHOUT ROWID%' order by name";

/// The last id Viber gave in a table: its counter, or the largest id in it.
pub fn last_id(con: &Connection, table: &str, id: &str) -> Result<i64> {
    let largest: i64 = con.query_row(&format!("select coalesce(max({id}), 0) from main.{table}"), [], |r| r.get(0))?;
    let counted: i64 = match columns(con, "main", "sqlite_sequence")?.is_empty() {
        true => 0,
        false => con.query_row(
            "select coalesce(max(cast(seq as integer)), 0) from main.sqlite_sequence where name = ?1",
            [table],
            |r| r.get(0),
        )?,
    };
    Ok(largest.max(counted).max(0))
}

/// The last ids of the contacts, the chats, the events and the reactions of `main`.
pub fn last_ids(con: &Connection) -> Result<[i64; 4]> {
    let reactions = !columns(con, "main", "Reactions")?.is_empty();
    Ok([
        last_id(con, "Contact", "ContactID")?,
        last_id(con, "ChatInfo", "ChatID")?,
        last_id(con, "Events", "EventID")?,
        if reactions { last_id(con, "Reactions", "ReactionID")? } else { 0 },
    ])
}

/// 27.x: the likes of the copy the profile has.
pub const KNOWN_LIKES: &str = "select o.EventID from old.Events o where o.Type = 3 and o.Token <> 0 \
     and o.Token in (select Token from main.Events where Type = 3)";

/// Leaves the chats of the copy that bring no message out of what is added.
pub const ONLY_CHATS_WITH_MESSAGES: &str = "delete from temp.vdb_kept_chats where old not in \
     (select ChatID from old.Events where ChatID is not null and EventID in (select old from temp.vdb_events))";

/// Leaves the people nothing added names out of what is added.
pub fn only_people_named(generation: Generation) -> String {
    let reactions = match generation {
        Generation::V27 => "",
        Generation::V29 => {
            " union select ContactID from old.Reactions where ContactID is not null \
             and ReactionID in (select old from temp.vdb_reactions)"
        }
    };
    format!(
        "delete from temp.vdb_kept_contacts where old not in (
           select ContactID from old.Events where ContactID is not null and EventID in (select old from temp.vdb_events)
           union select ContactID from old.ChatRelation where ChatID in (select old from temp.vdb_kept_chats){reactions})"
    )
}

/// 27.x: the likes added get their rows of LikeRelation, made from their text (the token of the liked message).
const LINK_ADDED_LIKES: &str = "insert or ignore into main.LikeRelation (LikeEventID, MessageToken) \
     select e.EventID, cast(m.Body as integer) from main.Events e join main.Messages m on m.EventID = e.EventID \
      where e.Type = 3 and e.EventID in (select new from temp.vdb_events) and cast(m.Body as integer) <> 0";

/// What was added is made history: the likes are linked, and nothing waits to be sent again (FR-007).
pub fn calm(con: &Connection, generation: Generation) -> Result<()> {
    let (table, status) = match generation {
        Generation::V27 => ("Messages", "Status"),
        Generation::V29 => ("Events", "MessageStatus"),
    };
    if generation == Generation::V27 && has_column(con, "main", "LikeRelation", "LikeEventID")? {
        con.execute(LINK_ADDED_LIKES, [])?;
    }
    if has_column(con, "main", table, status)? {
        con.execute(
            &format!(
                "update main.{table} set {status} = {SENT} where {status} in {UNSENT} \
                 and EventID in (select new from temp.vdb_events)"
            ),
            [],
        )?;
    }
    if has_column(con, "main", "Reactions", "Status")? {
        con.execute(
            &format!(
                "delete from main.Reactions where Status in {UNSENT} \
                 and ReactionID in (select new from temp.vdb_reactions)"
            ),
            [],
        )?;
    }
    Ok(())
}

/// The chats that got messages are read up to the newest one, unless the profile has unread ones of its own there.
/// Returns how many added messages Viber will show as unread.
pub fn read_marks(con: &Connection) -> Result<i64> {
    if !has_column(con, "main", "ChatInfo", "LastReadMessageToken")? {
        return Ok(0);
    }
    con.execute_batch(
        "drop table if exists temp.vdb_newest;
         create temp table vdb_newest as select ChatID chat, max(Token) token from main.Events
           where EventID in (select new from temp.vdb_events) group by ChatID;
         update main.ChatInfo set LastReadMessageToken = (select token from temp.vdb_newest where chat = ChatID)
          where ChatID in (select chat from temp.vdb_newest where token > coalesce(LastReadMessageToken, 0))
            and not exists (select 1 from main.Events e where e.ChatID = ChatInfo.ChatID and e.Direction = 0
                             and e.Token > coalesce(ChatInfo.LastReadMessageToken, 0)
                             and e.EventID not in (select new from temp.vdb_events));",
    )?;
    let here = "ChatID in (select chat from temp.vdb_newest)";
    if has_column(con, "main", "ChatInfo", "LastSeenMessageToken")? {
        con.execute_batch(&format!(
            "update main.ChatInfo set LastSeenMessageToken = LastReadMessageToken
              where {here} and coalesce(LastSeenMessageToken, 0) < LastReadMessageToken"
        ))?;
    }
    if has_column(con, "main", "ChatInfo", "LastReadMessageId")? {
        // the id a chat of the copy brings is one of the copy's numbering
        con.execute_batch(
            "update main.ChatInfo set LastReadMessageId =
               coalesce((select max(EventID) from main.Events e where e.Token = LastReadMessageToken and e.Token <> 0), 0)
              where ChatID in (select new from temp.vdb_kept_chats)",
        )?;
    }
    let unread = con.query_row(
        "select count(*) from main.Events e join main.ChatInfo i on i.ChatID = e.ChatID
          where e.EventID in (select new from temp.vdb_events) and e.Direction = 0
            and e.Token > coalesce(i.LastReadMessageToken, 0)",
        [],
        |r| r.get(0),
    )?;
    con.execute_batch("drop table temp.vdb_newest")?;
    Ok(unread)
}

/// The paths of the files of the messages added.
pub fn files(generation: Generation) -> &'static str {
    match generation {
        Generation::V27 => {
            "select PayloadPath from main.Messages where coalesce(PayloadPath, '') <> '' \
             and EventID in (select new from temp.vdb_events)"
        }
        Generation::V29 => {
            "select PayloadPath from main.Events where coalesce(PayloadPath, '') <> '' \
             and EventID in (select new from temp.vdb_events)"
        }
    }
}

/// Tokens the messages added share with another message.
pub const TWICE: &str = "select count(*) from (select Token from main.Events where Token <> 0 and Token in \
     (select Token from main.Events where EventID in (select new from temp.vdb_events)) group by Token having count(*) > 1)";

/// Messages without a chat, and how many messages there are.
pub const LOST_AND_ALL: &str = "select (select count(*) from main.Events where ChatID is not null \
     and ChatID not in (select ChatID from main.ChatInfo)), (select count(*) from main.Events)";

/// The names of the contacts: (ContactID, the name in the address book, the name the person gave).
pub const NAMES: &str = "select ContactID, coalesce(Name, ''), coalesce(ClientName, '') from main.Contact";

/// How many messages each chat has.
pub const PER_CHAT: &str = "select ChatID, count(*) from main.Events where ChatID is not null group by ChatID";

/// The contact and the one-to-one chat `go` become `keep`, pairs of (ContactID, ChatID) of one person: every row
/// that names them, the keys and names `keep` lacks, the later of the read marks.
pub fn join(con: &Connection, keep: (i64, i64), go: (i64, i64)) -> Result<()> {
    for (col, own, k, g) in [("ChatID", "ChatInfo", keep.1, go.1), ("ContactID", "Contact", keep.0, go.0)] {
        for t in tables_with(con, col)? {
            if t == own || t == "ChatRelation" || t.starts_with("Viberdb") {
                continue;
            }
            // a reaction both chats have of the same message stays once
            con.execute(&format!("update or ignore main.\"{t}\" set {col} = ?1 where {col} = ?2"), [k, g])?;
            con.execute(&format!("delete from main.\"{t}\" where {col} = ?1"), [g])?;
        }
    }
    con.execute(
        "update main.ChatRelation set ContactID = ?1 where ContactID = ?2 and ChatID <> ?3
            and ChatID not in (select ChatID from main.ChatRelation where ContactID = ?1)",
        [keep.0, go.0, go.1],
    )?;
    con.execute("delete from main.ChatRelation where ContactID = ?1 or ChatID = ?2", [go.0, go.1])?;
    join_rows(con, "Contact", "ContactID", (keep.0, go.0), &|c| {
        ["Name", "ClientName", "Number", "MID", "EncryptedMID", "DownloadID"]
            .contains(&c)
            .then(|| format!("coalesce(nullif(\"{c}\", ''), (select \"{c}\" from temp.vdb_gone_row))"))
    })?;
    join_rows(con, "ChatInfo", "ChatID", (keep.1, go.1), &|c| {
        ["LastReadMessageToken", "LastSeenMessageToken", "TimeStamp"]
            .contains(&c)
            .then(|| format!("max(coalesce(\"{c}\", 0), coalesce((select \"{c}\" from temp.vdb_gone_row), 0))"))
    })?;
    if has_column(con, "main", "ChatInfo", "LastReadMessageId")? {
        con.execute(
            "update main.ChatInfo set LastReadMessageId = coalesce((select max(EventID) from main.Events e
               where e.Token = LastReadMessageToken and e.Token <> 0), LastReadMessageId) where ChatID = ?1",
            [keep.1],
        )?;
    }
    Ok(())
}

/// The row `go` of a table leaves, after `value` said what its columns give to the row `keep`. It leaves first: its
/// keys are unique.
fn join_rows(
    con: &Connection,
    table: &str,
    id: &str,
    (keep, go): (i64, i64),
    value: &dyn Fn(&str) -> Option<String>,
) -> Result<()> {
    con.execute_batch("drop table if exists temp.vdb_gone_row")?;
    con.execute(&format!("create temp table vdb_gone_row as select * from main.{table} where {id} = {go}"), [])?;
    con.execute(&format!("delete from main.{table} where {id} = ?1"), [go])?;
    let sets: Vec<String> =
        columns(con, "main", table)?.iter().filter_map(|c| value(c).map(|v| format!("\"{c}\" = {v}"))).collect();
    if !sets.is_empty() {
        con.execute(&format!("update main.{table} set {} where {id} = ?1", sets.join(", ")), [keep])?;
    }
    con.execute_batch("drop table temp.vdb_gone_row")?;
    Ok(())
}
