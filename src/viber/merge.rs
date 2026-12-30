//! What the merge of a backup history (spec 002, `backup/history/`) asks of Viber's tables: the queries
//! it reads them with and which tables it carries over, so that the backup itself names no table of Viber.
//! `db` is the name of an attached database: `main` (the profile) or `old` (the previous history).

use rusqlite::Connection;

use super::codes::{CALL, EVENT_CALL, EVENT_MESSAGE, PIN};
use super::schema::{Generation, columns, has_column};
use crate::base::error::Result;

/// What the ids of a column are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Contact,
    Chat,
    Event,
    Reaction,
}

/// A table whose rows the merge carries over from the previous history: the rows are those of `key`, an
/// id of `of`; the columns of `refs` hold ids of other rows.
#[derive(Clone, Copy, Debug)]
pub struct Table {
    pub name: &'static str,
    pub key: &'static str,
    pub of: Id,
    pub refs: &'static [(&'static str, Id)],
    /// columns Viber keeps unique: a value the profile gives to another row is left out (null)
    pub unique: &'static [&'static str],
    /// a row that clashes with one of the profile is left out
    pub ignore: bool,
    /// its rows have no id of their own: those carried over get negative rowids, which Viber never gives, so
    /// that a row it adds later moves none of them
    pub nameless: bool,
}

const fn table(name: &'static str, key: &'static str, of: Id, refs: &'static [(&'static str, Id)]) -> Table {
    Table { name, key, of, refs, unique: &[], ignore: false, nameless: false }
}

/// A side table with rows of an event.
const fn side(name: &'static str) -> Table {
    Table { ignore: true, nameless: true, ..table(name, "EventID", Id::Event, &[]) }
}

const PEOPLE: &[(&str, Id)] = &[("ContactID", Id::Contact)];
const BOTH: &[(&str, Id)] = &[("ChatID", Id::Chat), ("ContactID", Id::Contact)];

/// The columns of a contact Viber keeps unique.
const CONTACT_KEYS: &[&str] = &["MID", "EncryptedMID", "Number"];

/// The columns of a contact that one history may know and the other not: the name in the address book, the
/// name the person gave in Viber and the keys.
const CONTACT_FILLED: &[&str] = &["Name", "ClientName", "Number", "MID", "EncryptedMID"];

/// Statements that fill the columns `main` leaves empty in a contact found in `old` too with the value `old`
/// has (spec 004 FR-027); a unique key another contact of `main` has stays empty. `found` is a temporary table
/// `(old, new)` of the contacts found in both.
pub fn fill_contacts(con: &Connection, found: &str) -> Result<Vec<String>> {
    let (mine, theirs) = (columns(con, "main", "Contact")?, columns(con, "old", "Contact")?);
    Ok(CONTACT_FILLED
        .iter()
        .filter(|c| mine.iter().any(|m| m == *c) && theirs.iter().any(|t| t == *c))
        .map(|c| {
            let unique = if CONTACT_KEYS.contains(c) {
                format!(" and f.v not in (select \"{c}\" from main.Contact where \"{c}\" is not null)")
            } else {
                String::new()
            };
            format!(
                "update main.Contact set \"{c}\" = f.v from (
                   select p.new id, min(o.\"{c}\") v from old.Contact o join {found} p on p.old = o.ContactID
                    where coalesce(o.\"{c}\", '') <> '' group by p.new) f
                  where main.Contact.ContactID = f.id and coalesce(main.Contact.\"{c}\", '') = ''{unique}"
            )
        })
        .collect())
}

/// The tables carried over, in this order: the contacts and chats first, then what refers to them.
pub fn carried(generation: Generation) -> Vec<Table> {
    let mut out = vec![
        Table { unique: CONTACT_KEYS, ..table("Contact", "ContactID", Id::Contact, &[]) },
        table("ChatInfo", "ChatID", Id::Chat, &[]),
        table("ChatRelation", "ChatID", Id::Chat, PEOPLE),
        table("Events", "EventID", Id::Event, BOTH),
    ];
    match generation {
        // a call of 27.x is an event with a row of Calls (spec 016 T015)
        Generation::V27 => {
            out.push(table("Messages", "EventID", Id::Event, &[]));
            out.push(table("Calls", "EventID", Id::Event, &[]));
        }
        Generation::V29 => out.push(Table { ignore: true, ..table("Reactions", "ReactionID", Id::Reaction, BOTH) }),
    }
    // the state of the files of a message and what Viber keeps about it (004 FR-028); not UploadFile: Viber
    // would go on sending what another installation had not sent
    out.extend([side("DownloadFile"), side("EventsMetaData")]);
    out
}

/// The rowid of a row carried over into a table without ids: the next free negative one; the rows that had one
/// come first, in the same order, and so keep it from run to run. `o` is the row of `old`.
pub fn nameless_rowid(table: &str) -> String {
    format!(
        "(select min(coalesce(min(rowid), 0), 0) from main.\"{table}\")
          - row_number() over (order by o.rowid >= 0, abs(o.rowid))"
    )
}

/// Statements that carry over what Viber keeps by the token of a chat or of a contact (004 FR-028), of the chats
/// of `chats` and the contacts of `contacts`, temporary tables with the column `old`; a value `main` has stays. A
/// contact both histories have gets what only the other one knows, as with its names (FR-027).
/// The token of a direct chat is a key of the other person.
pub fn carry_metadata(con: &Connection, chats: &str, contacts: &str) -> Result<Vec<String>> {
    let theirs = columns(con, "old", "Contact")?;
    let keys = |of: &str| -> Vec<String> {
        CONTACT_KEYS
            .iter()
            .filter(|k| theirs.iter().any(|t| t == *k))
            .map(|k| {
                format!("select cast(\"{k}\" as text) from old.Contact where \"{k}\" <> '' and ContactID in ({of})")
            })
            .collect()
    };
    let mut out = Vec::new();
    let mut carry = |table: &str, token: &str, tokens: &[String]| -> Result<()> {
        if has_column(con, "main", table, token)? && has_column(con, "old", table, token)? && !tokens.is_empty() {
            out.push(format!(
                "insert or ignore into main.{table} (rowid, {token}, Type, Value)
                 select {}, o.{token}, o.Type, o.Value from old.{table} o where o.{token} in ({})
                    and not exists (select 1 from main.{table} m where m.{token} = o.{token} and m.Type = o.Type)",
                nameless_rowid(table),
                tokens.join(" union ")
            ));
        }
        Ok(())
    };
    carry("ContactMetaData", "ContactToken", &keys(&format!("select old from {contacts}")))?;
    if has_column(con, "old", "ChatInfo", "Token")? {
        let mut tokens = keys(&format!(
            "select r.ContactID from old.ChatRelation r join old.ChatInfo i on i.ChatID = r.ChatID
              where coalesce(i.Token, 0) = 0 and i.ChatID in (select old from {chats})"
        ));
        tokens.push(format!(
            "select cast(Token as text) from old.ChatInfo where coalesce(Token, 0) <> 0 and ChatID in (select old from {chats})"
        ));
        carry("ChatsMetaData", "ChatToken", &tokens)?;
    }
    Ok(out)
}

/// The messages of `db` as (EventID, Token, ChatID, TimeStamp, Direction, code, the token of the message an
/// edit changes or null); on 27.x the calls too,
/// as messages of type CALL (as on 29.x and in the reading, spec 016 FR-011).
pub fn messages(con: &Connection, generation: Generation, db: &str) -> Result<String> {
    Ok(match generation {
        Generation::V29 => format!(
            "select EventID, Token, ChatID, TimeStamp, Direction, MessageType, {} from {db}.Events",
            super::sql::edit_token("Info")
        ),
        Generation::V27 => {
            let calls = if has_column(con, db, "Calls", "EventID")? {
                format!(
                    " union all select e.EventID, e.Token, e.ChatID, e.TimeStamp, e.Direction, {CALL}, null from {db}.Events e \
                     join {db}.Calls c on c.EventID = e.EventID where e.Type = {EVENT_CALL}"
                )
            } else {
                String::new()
            };
            format!(
                "select e.EventID, e.Token, e.ChatID, e.TimeStamp, e.Direction, m.Type, {} from {db}.Events e \
                 join {db}.Messages m on m.EventID = e.EventID where e.Type = {EVENT_MESSAGE}{calls}",
                super::sql::edit_token("m.Info")
            )
        }
    })
}

/// The edited messages of `db` and the time of their latest edit: (Info.edit.token, max TimeStamp) of the edit
/// events (an edit is an event of its own that names the token of the message it changes; the message shows
/// the new text).
pub fn edit_times(generation: Generation, db: &str) -> String {
    match generation {
        Generation::V29 => format!(
            "select {} t, max(TimeStamp) from {db}.Events where t is not null group by t",
            super::sql::edit_token("Info")
        ),
        Generation::V27 => format!(
            "select {} t, max(e.TimeStamp) from {db}.Events e \
             join {db}.Messages m on m.EventID = e.EventID where t is not null group by t",
            super::sql::edit_token("m.Info")
        ),
    }
}

/// `"name"` if the columns have it, else null.
fn column_or_null(cols: &[String], name: &str) -> String {
    if cols.iter().any(|c| c == name) { format!("\"{name}\"") } else { "null".into() }
}

/// The contacts of `db` as (ContactID, MID, EncryptedMID, Number); a column the table lacks is null.
pub fn contacts(con: &Connection, db: &str) -> Result<String> {
    let cols = columns(con, db, "Contact")?;
    Ok(format!(
        "select ContactID, {}, {}, {} from {db}.Contact",
        column_or_null(&cols, "MID"),
        column_or_null(&cols, "EncryptedMID"),
        column_or_null(&cols, "Number")
    ))
}

/// The members of chats in `db` as (ChatID, ContactID).
pub fn members(db: &str) -> String {
    format!("select ChatID, ContactID from {db}.ChatRelation")
}

/// The chats of `db` as (ChatID, Token, Flags, PGType); a column the table lacks is null.
pub fn chats(con: &Connection, db: &str) -> Result<String> {
    let cols = columns(con, db, "ChatInfo")?;
    Ok(format!(
        "select ChatID, {}, {}, {} from {db}.ChatInfo",
        column_or_null(&cols, "Token"),
        column_or_null(&cols, "Flags"),
        column_or_null(&cols, "PGType")
    ))
}

/// The EventIDs of the profile.
pub const EVENT_IDS: &str = "select EventID from main.Events";

/// 27.x: the likes of the previous history as (EventID, the token of the liked message as text).
pub const OLD_LIKES: &str = "select e.EventID, m.Body from old.Events e left join old.Messages m on m.EventID = e.EventID \
     where e.Type = 3";

/// 27.x: gives every like of `main` without a row of LikeRelation its row, from the text of the like (the token of
/// the liked message). A like carried over comes without one, and so did those of the copies made before; Viber
/// and the translation to 83 find a like only by that row. The rowids are negative, made of the EventID: Viber
/// never gives such, and they stay the same from run to run.
pub fn link_likes(con: &Connection) -> Result<()> {
    let cols = columns(con, "main", "LikeRelation")?;
    if !["LikeEventID", "MessageToken"].iter().all(|c| cols.iter().any(|x| x == c)) {
        return Ok(());
    }
    con.execute_batch(
        "insert or ignore into main.LikeRelation (rowid, LikeEventID, MessageToken)
         select case when e.EventID > 0 then -2 * e.EventID else 2 * e.EventID - 1 end, e.EventID, cast(m.Body as integer)
           from main.Events e join main.Messages m on m.EventID = e.EventID
          where e.Type = 3 and cast(m.Body as integer) <> 0
            and e.EventID not in (select LikeEventID from main.LikeRelation where LikeEventID is not null)",
    )?;
    Ok(())
}

/// 29.x: whether `db` has the table of reactions.
pub fn has_reactions(con: &Connection, db: &str) -> Result<bool> {
    Ok(!columns(con, db, "Reactions")?.is_empty())
}

/// 29.x: the ReactionIDs of the profile.
pub const REACTION_IDS: &str = "select ReactionID from main.Reactions";
/// 29.x: the reactions of the previous history as (ReactionID, MessageToken).
pub const OLD_REACTIONS: &str = "select ReactionID, MessageToken from old.Reactions";

/// The messages `forget` takes out, as `(EventID, Token)`: a table of the connection, not of the history.
pub const GONE: &str = "create temp table Gone(EventID integer primary key, Token integer not null)";
/// The tokens of `Gone`; 0 is no token, many messages may have it.
const GONE_TOKENS: &str = "(select Token from temp.Gone where Token <> 0)";

/// What `forget` deletes (spec 020 FR-004): the messages of `Gone`, the events of their edits (they hold the
/// later text), the likes of 27.x and the reactions of 29.x; then rows of Messages and Calls without an event.
pub fn forget_messages(con: &Connection, generation: Generation) -> Result<Vec<String>> {
    let edits = |info: &str| {
        format!(
            "case when {info} like '%\"edit\"%' and json_valid({info})
             then json_extract({info}, '$.edit.token') in {GONE_TOKENS} end"
        )
    };
    let gone = "EventID in (select EventID from temp.Gone)";
    let mut out = match generation {
        Generation::V29 => vec![format!("delete from main.Events where {gone} or {}", edits("Info"))],
        Generation::V27 => vec![
            format!(
                "delete from main.Events where {gone} or EventID in (select m.EventID from main.Messages m
                  where (m.Body in (select cast(Token as text) from temp.Gone where Token <> 0)
                         and m.EventID in (select EventID from main.Events where Type = 3)) or {})",
                edits("m.Info")
            ),
            "delete from main.Messages where EventID not in (select EventID from main.Events)".into(),
        ],
    };
    if has_reactions(con, "main")? {
        out.push(format!("delete from main.Reactions where MessageToken in {GONE_TOKENS}"));
    }
    Ok(out)
}

/// The text of the messages of `Gone` in the messages that stay: the quotes of replies and the pins. The reply
/// still names the token it answers.
pub fn forget_quotes(generation: Generation) -> [String; 2] {
    let (table, kind) = match generation {
        Generation::V29 => ("Events", "MessageType"),
        Generation::V27 => ("Messages", "Type"),
    };
    let of = |key: &str| {
        format!(
            "case when Info like '%\"{key}\"%' and json_valid(Info)
             then json_extract(Info, '$.{key}.token') in {GONE_TOKENS} end"
        )
    };
    [
        format!(
            "update main.{table} set Info = json_remove(Info, '$.quote.text', '$.quote.name',
               '$.quote.textMetaInfo', '$.quote.textMetaInfo_v2') where {}",
            of("quote")
        ),
        format!(
            "update main.{table} set Body = null, Info = json_remove(Info, '$.pin.text', '$.pin.extended')
             where {kind} = {PIN} and {}",
            of("pin")
        ),
    ]
}

/// The rows of forgotten events in the side tables the database has: every table with an `EventID` (transfers,
/// metadata, reminders, calls) and the likes of 27.x.
pub fn forget_sides(con: &Connection) -> Result<Vec<String>> {
    let mut out: Vec<String> = tables_with(con, "EventID")?
        .into_iter()
        .filter(|t| t != "Events" && !t.starts_with("Viberdb"))
        .map(|t| {
            format!("delete from main.\"{t}\" where EventID <> 0 and EventID not in (select EventID from main.Events)")
        })
        .collect();
    if !columns(con, "main", "LikeRelation")?.is_empty() {
        out.push("delete from main.LikeRelation where LikeEventID not in (select EventID from main.Events)".into());
    }
    Ok(out)
}

/// Deletes the message ?1 of the profile (its rows in every table that holds a message).
pub fn delete_message(generation: Generation) -> &'static [&'static str] {
    match generation {
        Generation::V29 => &["delete from main.Events where EventID = ?1"],
        Generation::V27 => {
            &["delete from main.Events where EventID = ?1", "delete from main.Messages where EventID = ?1"]
        }
    }
}

/// Every message of the history as translated from the schema ?1 (`ViberdbOrigin`), unless it has an
/// origin already.
/// Every message of a history built from a source alone (004 FR-004) as not seen in a profile: a later run
/// from a profile never marks them deleted for their absence there.
pub const MARK_UNSEEN: &str =
    "insert or ignore into ViberdbOrigin (EventID, Token, Profile) select EventID, Token, 0 from Events;
     update ViberdbOrigin set Profile = 0;";

pub const MARK_TRANSLATED: &str =
    "insert or ignore into ViberdbOrigin (EventID, Token, Schema, Profile) select EventID, Token, ?1, 1 from Events";

/// The versions of the previous history the profile does not have (the same tables, an older schema: the
/// history keeps the newer one).
pub const KEEP_VERSIONS: &str = "insert into main.Versions select * from old.Versions \
     where VersionNumber not in (select VersionNumber from main.Versions)";

/// The indexes of the previous history on the tables a translation from 69 makes anew.
pub const OLD_INDEXES: &str = "select sql from old.sqlite_master where type = 'index' and sql is not null \
     and tbl_name in ('Events', 'Reactions')";

/// The tokens of the messages of a history.
pub const EVENT_TOKENS: &str = "select Token from main.Events where Token is not null";

/// The tables of `main` with the column `col`.
pub(super) fn tables_with(con: &Connection, col: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(
        "select m.name from main.sqlite_master m where m.type = 'table'
           and exists (select 1 from pragma_table_info(m.name) p where p.name = ?1) order by m.name",
    )?;
    let names = st.query_map([col], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(names)
}

/// The messages of the chats of `temp.vdb_skip` out of `main` (spec 021): their events and every row that
/// refers to them (a table with `EventID`, the likes of 27.x), and the rows of other tables that name those
/// chats (reactions, reminders); the records of the chats (`ChatInfo`) and their members stay, and so do the
/// tables of viberdb.
pub fn strip_chats(con: &Connection) -> Result<()> {
    con.execute_batch(
        "drop table if exists temp.vdb_gone; create temp table vdb_gone(id INTEGER PRIMARY KEY);
         insert into temp.vdb_gone select EventID from main.Events where ChatID in (select id from temp.vdb_skip);",
    )?;
    for t in tables_with(con, "EventID")? {
        if t != "Events" && !t.starts_with("Viberdb") {
            con.execute_batch(&format!("delete from main.\"{t}\" where EventID in (select id from temp.vdb_gone)"))?;
        }
    }
    if !columns(con, "main", "LikeRelation")?.is_empty() {
        con.execute_batch("delete from main.LikeRelation where LikeEventID in (select id from temp.vdb_gone)")?;
    }
    for t in tables_with(con, "ChatID")? {
        if !["Events", "ChatInfo", "ChatRelation"].contains(&t.as_str()) && !t.starts_with("Viberdb") {
            con.execute_batch(&format!("delete from main.\"{t}\" where ChatID in (select id from temp.vdb_skip)"))?;
        }
    }
    con.execute_batch(
        "delete from main.Events where EventID in (select id from temp.vdb_gone); drop table temp.vdb_gone;",
    )?;
    Ok(())
}

/// The chats of `temp.vdb_skip` that keep no message out of `main` (spec 021): their records, members, the
/// journal of members, the metadata Viber keeps by their token, every row that names them.
pub fn drop_empty_chats(con: &Connection) -> Result<()> {
    con.execute_batch(
        "delete from temp.vdb_skip where id in (select ChatID from main.Events where ChatID is not null);",
    )?;
    if has_column(con, "main", "ChatsMetaData", "ChatToken")? && has_column(con, "main", "ChatInfo", "Token")? {
        con.execute_batch(
            "delete from main.ChatsMetaData where ChatToken in
               (select Token from main.ChatInfo where ChatID in (select id from temp.vdb_skip) and coalesce(Token, 0) <> 0)",
        )?;
    }
    for t in tables_with(con, "ChatID")? {
        if t != "Events" {
            con.execute_batch(&format!("delete from main.\"{t}\" where ChatID in (select id from temp.vdb_skip)"))?;
        }
    }
    Ok(())
}
