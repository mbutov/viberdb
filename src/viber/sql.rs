//! SQL over the tables of Viber. Messages and reactions come as one normalized subquery with the same
//! columns for every schema: EventID, TimeStamp, Direction, etype, ChatID, ContactID, Token, mtype, Body,
//! Info, PayloadPath, ThumbnailPath, flag, cflag, duration (`MESSAGE_COLUMNS`; the flag of the message and the
//! client flag, 0 when the database has none; the duration of a call in seconds, null for other rows, spec 009);
//! the code above it does not see the schema.

use rusqlite::Connection;

use super::codes::{CALL, DELETED_FOR_EVERYONE, EVENT_CALL, EVENT_MESSAGE, EVENT_REACTION, TypeSet};
use super::schema::{Generation, Layout, columns};
use crate::base::error::Result;

/// The number of columns of `messages`.
pub const MESSAGE_COLUMNS: usize = 15;

/// The token of the message an edit event changes, from its `info` (Info.edit.token), else null. A `case`, not
/// an `and`: SQLite evaluates both sides of an `and` in a value, and json_extract fails on text that is not JSON.
pub fn edit_token(info: &str) -> String {
    format!("case when {info} like '%\"edit\"%' and json_valid({info}) then json_extract({info}, '$.edit.token') end")
}

/// The token of the message an edit event changes (Info.edit.token), else null; `e.Info` of `messages`.
/// Info is checked first: json_extract fails on text that is not JSON.
pub const EDIT_OF: &str = "case when e.Info like '%\"edit\"%' and json_valid(e.Info) \
     then json_extract(e.Info, '$.edit.token') end";

/// Not an edit event whose original is in the history (the original shows the new text).
pub const NOT_A_SHOWN_EDIT: &str = "coalesce(case when e.Info like '%\"edit\"%' and json_valid(e.Info) \
     then json_extract(e.Info, '$.edit.token') end in (select Token from Events), 0) = 0";

/// Contacts: id, name, client name, phone.
pub const CONTACTS: &str = "select ContactID, Name, ClientName, Number from Contact";
/// The contacts with what only `contacts` shows and exports (spec 006): id, birthday (`DateOfBirth`), the id of
/// the avatar (`DownloadID`); null for a column the table lacks. Not in `CONTACTS`, which a backup hashes.
pub fn contact_extras(con: &Connection) -> Result<String> {
    let cols = columns(con, "main", "Contact")?;
    let col = |c: &str| if cols.iter().any(|x| x == c) { c.to_string() } else { "null".to_string() };
    Ok(format!("select ContactID, {}, {} from Contact", col("DateOfBirth"), col("DownloadID")))
}

/// The members of chats with their roles (spec 008): chat, contact, `PGRole` (null when the table has none).
pub fn member_roles(con: &Connection) -> Result<String> {
    let role = if columns(con, "main", "ChatRelation")?.iter().any(|c| c == "PGRole") { "PGRole" } else { "null" };
    Ok(format!("select ChatID, ContactID, {role} from ChatRelation"))
}

/// Members of chats: chat, contact.
pub const MEMBERS: &str = "select ChatID, ContactID from ChatRelation";

/// Chats: id, name, flags (0 when the database has none).
fn chat_rows(layout: Layout) -> String {
    let flags = if layout.chat_flags { "Flags" } else { "0" };
    format!("select ChatID, Name, {flags} from ChatInfo")
}

/// Chats: id, name, flags (0 when the database has none), PGType (null when it has none).
pub fn chats(layout: Layout) -> String {
    let flags = if layout.chat_flags { "Flags" } else { "0" };
    let kind = if layout.chat_kind { "PGType" } else { "null" };
    format!("select ChatID, Name, {flags}, {kind} from ChatInfo")
}

/// One row per message (and, with `reactions_of` = the contact of the owner, per reaction) in the columns
/// of MESSAGE_COLUMNS.
pub fn messages(layout: Layout, reactions_of: Option<i64>) -> String {
    let flags = |table: &str, flag: &str| {
        let col = |has: bool, name: &str| if has { format!("coalesce({table}.{name}, 0)") } else { "0".into() };
        format!("{} flag, {} cflag", col(layout.message_flag, flag), col(layout.client_flag, "ClientFlag"))
    };
    match (layout.generation, reactions_of) {
        (Generation::V29, Some(owner)) => {
            format!("({} union all {})", messages_29(layout, &flags("Events", "MessageFlag")), reactions_29(owner))
        }
        (Generation::V29, None) => format!("({})", messages_29(layout, &flags("Events", "MessageFlag"))),
        (Generation::V27, _) => format!(
            "(select e.EventID, e.TimeStamp, e.Direction, e.Type etype, e.ChatID, e.ContactID, e.Token, \
             m.Type mtype, {} Body, m.Info, m.PayloadPath, m.ThumbnailPath, {}, null duration \
             from Events e left join Messages m on m.EventID = e.EventID \
             where e.Type in ({}){})",
            // the number of a sticker, where 29.x keeps it (spec 003 FR-018; as the migration 69 -> 83)
            if layout.sticker_column {
                "case when m.Type = 4 and coalesce(m.StickerID, 0) > 0 then cast(m.StickerID as text) else m.Body end"
            } else {
                "m.Body"
            },
            flags("m", "Flag"),
            if reactions_of.is_some() {
                format!("{EVENT_MESSAGE}, {EVENT_REACTION}")
            } else {
                EVENT_MESSAGE.to_string()
            },
            if layout.calls_table { format!(" union all {}", calls_27(layout)) } else { String::new() }
        ),
    }
}

/// 27.x: the calls (Events.Type 1 with a row of Calls) as messages of type CALL, with `call_type` and
/// `call_status` in the Info of 29.x (spec 016 FR-011): the same record on every schema.
fn calls_27(layout: Layout) -> String {
    let duration = if layout.call_duration { "c.Duration" } else { "null" };
    format!(
        "select e.EventID, e.TimeStamp, e.Direction, {EVENT_MESSAGE} etype, e.ChatID, e.ContactID, e.Token, \
         {CALL} mtype, null Body, \
         json_object('desktop_info', json_object('call_type', c.Type, 'call_status', c.Status)) Info, \
         null PayloadPath, null ThumbnailPath, 0 flag, 0 cflag, {duration} duration \
         from Events e join Calls c on c.EventID = e.EventID where e.Type = {EVENT_CALL}"
    )
}

/// 29.x: the messages in the columns of `messages`, with the flag columns `flags`.
fn messages_29(layout: Layout, flags: &str) -> String {
    // Events.Duration is a call in seconds, a voice message in ms: only that of a call
    let duration =
        if layout.call_duration { format!("case when MessageType = {CALL} then Duration end") } else { "null".into() };
    format!(
        "select EventID, TimeStamp, Direction, {EVENT_MESSAGE} etype, ChatID, ContactID, Token, \
         MessageType mtype, Body, Info, PayloadPath, ThumbnailPath, {flags}, {duration} duration from Events"
    )
}

/// 29.x: the reactions in the columns of `messages` (EventID is the ReactionID).
fn reactions_29(owner: i64) -> String {
    format!(
        "select ReactionID EventID, TimeStamp, ContactID = {owner} Direction, {EVENT_REACTION} etype, ChatID, \
         ContactID, Token, null mtype, MessageToken Body, null Info, null PayloadPath, null ThumbnailPath, \
         0 flag, 0 cflag, null duration from Reactions"
    )
}

/// 29.x: the reactions alone, as a subquery in the columns of `messages`.
pub fn reactions(owner: i64) -> String {
    format!("({})", reactions_29(owner))
}

/// Rows of `messages` of the codes of `t`: `e.mtype` is the code, null for a message without one.
pub fn type_condition(t: &TypeSet) -> String {
    let mut parts = Vec::new();
    if !t.codes.is_empty() {
        let list: Vec<String> = t.codes.iter().map(i64::to_string).collect();
        parts.push(format!("e.mtype in ({})", list.join(", ")));
    }
    if t.unknown {
        parts.push(format!("(e.mtype is null and e.etype = {EVENT_MESSAGE})"));
    }
    if parts.is_empty() { "0".to_string() } else { format!("({})", parts.join(" or ")) }
}

/// Rows of `messages` deleted in Viber: of the codes of `deleted`, or, with `marks`, marked in the history
/// of a backup copy (`ViberdbDeleted`, a table of viberdb).
pub fn deleted_condition(marks: bool) -> String {
    let codes = format!("e.mtype = {DELETED_FOR_EVERYONE}");
    if marks {
        format!("({codes} or (e.etype = {EVENT_MESSAGE} and e.EventID in (select EventID from ViberdbDeleted)))")
    } else {
        codes
    }
}

/// Per chat: id, messages (edits that are shown by their original left out), first and last time.
pub fn chat_stats(layout: Layout) -> String {
    format!(
        "select ChatID, count(*) n, min(TimeStamp) first, max(TimeStamp) last from {} e \
         where {NOT_A_SHOWN_EDIT} group by ChatID",
        messages(layout, None)
    )
}

/// The tokens of the messages that were edited.
pub fn edited(layout: Layout) -> String {
    format!("select {EDIT_OF} t from {} e where t is not null", messages(layout, None))
}

/// The last event (each part of a cursor only grows).
pub const LAST_EVENT_ID: &str = "select max(EventID) from Events";
/// The last reaction (29.x).
pub const LAST_REACTION_ID: &str = "select max(ReactionID) from Reactions";

/// Counts of `info`.
pub const COUNT_EVENTS: &str = "select count(*) from Events";
pub const COUNT_CHATS: &str = "select count(*) from ChatInfo";
pub const COUNT_CONTACTS: &str = "select count(*) from Contact";
/// The local time of the last event.
pub const LAST_EVENT_TIME: &str = "select datetime(max(TimeStamp)/1000,'unixepoch','localtime') from Events";

/// Avatars of a profile: what, table, id column, column of the file name.
pub const AVATARS: [(&str, &str, &str, &str); 2] =
    [("contact", "Contact", "ContactID", "DownloadID"), ("chat", "ChatInfo", "ChatID", "IconID")];

/// What the comparison of a sync (spec 013) reads of a database: the message rows by EventID.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compared {
    pub merged: bool,
    pub has_events: bool,
    pub has_messages: bool,
    /// 29.x: Events.Duration (of calls)
    pub has_duration: bool,
}

impl Compared {
    pub fn of(con: &Connection) -> Result<Compared> {
        let events = columns(con, "main", "Events")?;
        Ok(Compared {
            merged: events.iter().any(|c| c == "MessageType"),
            has_events: !events.is_empty(),
            has_messages: !columns(con, "main", "Messages")?.is_empty(),
            has_duration: events.iter().any(|c| c == "Duration"),
        })
    }

    /// The message rows as (id, code, chat, token, ts, edit, call), `filter` added to their condition (it
    /// names the columns of `e`, Events), in EventID order.
    pub fn rows(self, filter: &str) -> String {
        let edit = |info: &str| format!("{} is not null", edit_token(info));
        if self.merged {
            let duration = if self.has_duration { "e.Duration" } else { "''" };
            format!(
                "select e.EventID id, coalesce(e.MessageType, 0) code, e.ChatID chat, e.Token token, \
                 e.TimeStamp ts, {} edit, case when e.MessageType = {CALL} then coalesce(e.Info, '') || '|' || \
                 coalesce({duration}, '') || '|' || coalesce(e.Body, '') end call \
                 from Events e where 1{filter} order by e.EventID",
                edit("e.Info")
            )
        } else {
            let (code, info, join) = if self.has_messages {
                ("m.Type", edit("m.Info"), "left join Messages m on m.EventID = e.EventID")
            } else {
                ("0", "0".to_string(), "")
            };
            format!(
                "select e.EventID id, coalesce({code}, 0) code, e.ChatID chat, e.Token token, e.TimeStamp ts, \
                 {info} edit, null call from Events e {join} where e.Type = {EVENT_MESSAGE}{filter} order by e.EventID"
            )
        }
    }

    /// The tables whose rows hold a message (27.x: Events and Messages).
    pub fn tables(self) -> &'static [&'static str] {
        if self.has_messages && !self.merged { &["Events", "Messages"] } else { &["Events"] }
    }
}

/// The EventIDs of the rows of `table` (from `Compared::tables`) with these rowids.
pub fn event_ids_by_rowid(table: &str, rowids: &str) -> String {
    format!("select EventID from {table} where rowid in ({rowids})")
}

/// The name and flags of a chat (?1).
pub fn chat_name_flags(con: &Connection) -> Result<Option<String>> {
    let cols = columns(con, "main", "ChatInfo")?;
    if cols.is_empty() {
        return Ok(None);
    }
    let flags = if cols.iter().any(|c| c == "Flags") { "Flags" } else { "0" };
    Ok(Some(format!("select Name, coalesce({flags}, 0) from ChatInfo where ChatID = ?1")))
}

/// The number of members of a chat (?1).
pub const CHAT_MEMBERS: &str = "select count(*) from ChatRelation where ChatID = ?1";

/// What the history shows, row by row in a fixed order (backup #191): the messages (with the reactions,
/// `reactions_of` the contact of the owner), the chats, their members, the contacts. Columns that change
/// without a new record (read marks, statuses, the time a chat was opened) are not in these rows.
///
/// `without`: a condition on `ChatID` that leaves out chats (spec 021: those the filter of a copy skips),
/// for the messages, chats and members; empty for every chat.
///
/// The rows come in no order: the fingerprint does not depend on it, and sorting every text goes to the disk.
///
/// Left out as well (#288): the counters of comments under a post of a channel (`UNCOUNTED`), and the contacts
/// nothing in the history names (`SHOWN_CONTACTS`), which Viber adds and removes on its own.
pub fn content(layout: Layout, reactions_of: Option<i64>, without: &str) -> Vec<String> {
    let w = |alias: &str| if without.is_empty() { String::new() } else { format!(" where {alias}ChatID {without}") };
    // the 14 columns hashed before the duration came (spec 009): a copy is not built anew for it
    let hashed = "e.EventID, e.TimeStamp, e.Direction, e.etype, e.ChatID, e.ContactID, e.Token, e.mtype, e.Body, \
                  {info}, e.PayloadPath, e.ThumbnailPath, e.flag, e.cflag";
    let hashed = hashed.replace("{info}", UNCOUNTED);
    vec![
        format!("select {hashed} from {} e{}", messages(layout, reactions_of), w("e.")),
        format!("select * from ({}){}", chat_rows(layout), w("")),
        format!("select * from ({MEMBERS}){}", w("")),
        format!("select * from ({CONTACTS}) where {}", shown_contacts(layout)),
    ]
}

/// The Info of a message `e` without the counters of the comments under a post.
const UNCOUNTED: &str = "case when e.Info like '%\"comments_count\"%' and json_valid(e.Info) \
    then json_remove(e.Info, '$.desktop_info.comments_count', '$.desktop_info.last_comment_num', \
                     '$.desktop_info.last_comment_token') else e.Info end";

/// The condition on `ContactID` of the contacts the history shows somewhere: in the address book or with a
/// phone, the author of a message or a reaction, a member of a chat.
pub fn shown_contacts(layout: Layout) -> String {
    let reactions = if layout.reactions_table { " union select ContactID from Reactions" } else { "" };
    format!(
        "ContactID in (select ContactID from Contact where coalesce(Name, '') <> '' or coalesce(Number, '') <> '' \
         union select ContactID from Events union select ContactID from ChatRelation{reactions})"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sorting every message wrote 74 MB of temporary files at each update of a backup copy.
    #[test]
    fn the_content_of_a_history_is_read_without_sorting() {
        for reactions_table in [false, true] {
            let generation = if reactions_table { Generation::V29 } else { Generation::V27 };
            let layout = Layout {
                generation,
                reactions_table,
                chat_flags: true,
                chat_kind: true,
                message_flag: true,
                client_flag: true,
                calls_table: true,
                sticker_column: true,
                call_duration: true,
            };
            for q in content(layout, Some(1), "not in (1)") {
                assert!(!q.to_lowercase().contains("order by"), "{q}");
            }
        }
    }
}
