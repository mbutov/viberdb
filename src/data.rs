//! Queries over a decrypted (plain) copy of viber.db.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine;
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use md5::{Digest, Md5};
use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::ValueRef;
use serde_json::{Map, Value};

use crate::db::{self, clean};
use crate::error::{Result, fail};
use crate::keys::hex;
use crate::out::{plain, truthy};
use crate::paths::show;
use crate::profile::{Account, Profile};

pub const EVENT_MESSAGE: i64 = 0;
pub const EVENT_REACTION: i64 = 3;

/// SQL: the token of the message an edit event changes (Info.edit.token), else null; `e.Info` of
/// events_source. Info is checked first: json_extract fails on text that is not JSON.
const EDIT_OF: &str = "case when e.Info like '%\"edit\"%' and json_valid(e.Info) \
     then json_extract(e.Info, '$.edit.token') end";

/// SQL: not an edit event whose original is in the history (the original shows the new text).
const NOT_A_SHOWN_EDIT: &str = "coalesce(case when e.Info like '%\"edit\"%' and json_valid(e.Info) \
     then json_extract(e.Info, '$.edit.token') end in (select Token from Events), 0) = 0";

/// Messages.Type in Viber 27.x (Events.Type = 0), Events.MessageType in Viber 29.x; see docs/en/schema.md.
fn message_type(code: i64) -> Option<&'static str> {
    Some(match code {
        1 => "text",
        2 => "photo",
        3 => "video",
        4 => "sticker",
        5 => "location",
        6 | 7 => "voice",
        8 => "formatted",
        9 => "link",
        10 => "contact",
        11 => "file",
        15 => "pin",
        // 66: deleted by a community admin; 72: deleted for everyone (Body and Info are cleared)
        66 | 72 => "deleted",
        77 => "service",
        80 => "call",
        _ => return None,
    })
}

/// Local time of an epoch-ms timestamp, "YYYY-MM-DD HH:MM:SS".
pub fn ts_local(ms: &Value) -> String {
    let ms = ms.as_f64().unwrap_or(0.0);
    let secs = (ms / 1000.0).floor() as i64;
    match Local.timestamp_opt(secs, 0).earliest() {
        Some(t) => t.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => String::new(),
    }
}

/// '2026-11-01' or '2026-11-01 12:30' (local time) -> epoch ms.
pub fn parse_time(s: &str) -> Result<i64> {
    let naive = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M"))
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d").map(|d| d.and_hms_opt(0, 0, 0).unwrap_or_default()));
    let Ok(naive) = naive else {
        return fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]]"));
    };
    // a time inside a DST gap does not exist: take the same wall time an hour later
    let local = Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Local.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest());
    match local {
        Some(t) => Ok(t.timestamp_millis()),
        None => fail(format!("bad time '{s}', use YYYY-MM-DD[ HH:MM[:SS]]")),
    }
}

/// Case-insensitive substring test for any script; SQLite LIKE folds ASCII only.
fn contains(haystack: ValueRef<'_>, needle: &str) -> bool {
    match haystack {
        ValueRef::Null => false,
        other => db::text(other).to_lowercase().contains(needle),
    }
}

/// Fields of Info (the JSON metadata of a message) that hold text a person would search for:
/// file names, link previews, shared contacts, pins, invitations. The quoted text of a reply is
/// left out: it belongs to the other message, which is found by itself.
const INFO_TEXT: [&[&str]; 11] = [
    &["fileInfo", "FileName"],
    &["Text"],
    &["Title"],
    &["URL"],
    &["Name"],
    &["PhoneNumber"],
    &["pin", "text"],
    &["groupReferralInfo", "groupName"],
    &["inviteCommunityInfo", "communityName"],
    &["inviteCommunityInfo", "communityDescription"],
    &["chatReferralInfo", "name"],
];

/// Whether one of the INFO_TEXT fields of a message contains the (lowercase) needle.
fn info_contains(info: ValueRef<'_>, needle: &str) -> bool {
    let ValueRef::Text(raw) = info else { return false };
    let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(raw) else { return false };
    INFO_TEXT.iter().any(|path| {
        let mut v = m.get(path[0]);
        for key in &path[1..] {
            v = v.and_then(|x| x.get(*key));
        }
        v.and_then(Value::as_str).is_some_and(|s| s.to_lowercase().contains(needle))
    })
}

/// fileInfo.FileHash (base64 of md5) as hex; "" when it is absent or malformed.
pub fn md5_hex(file_hash: Option<&Value>) -> String {
    match file_hash.and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(s) => base64::engine::general_purpose::STANDARD.decode(s).map(|b| hex(&b)).unwrap_or_default(),
        None => String::new(),
    }
}

#[derive(Clone, Debug)]
pub struct Contact {
    pub id: i64,
    pub name: String,
    pub phone: String,
}

impl Contact {
    pub fn to_json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("id".into(), Value::from(self.id));
        m.insert("name".into(), Value::from(self.name.clone()));
        m.insert("phone".into(), Value::from(self.phone.clone()));
        m
    }
}

#[derive(Clone, Debug)]
pub struct Chat {
    pub id: i64,
    pub name: String,
    pub kind: &'static str,
    pub members: usize,
    pub phones: Vec<String>,
    pub messages: i64,
    pub first: String,
    pub last: String,
}

/// One message (or reaction) as an ordered JSON object, the record printed by `messages` and `search`.
pub type Message = Map<String, Value>;

#[derive(Default)]
pub struct Query<'a> {
    pub chat_ids: Option<&'a [i64]>,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub text: Option<&'a str>,
    pub limit: Option<i64>,
    pub reactions: bool,
    pub newest_first: bool,
    /// search the whole JSON metadata, not only the INFO_TEXT fields
    pub meta: bool,
}

/// A position in the history of an account: the last event seen, (29.x, where reactions have a table
/// of their own) the last reaction, and the last record of the deletion journal of the cache
/// (journal.rs). All three only grow (AUTOINCREMENT), so a cursor stays valid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub event: i64,
    pub reaction: i64,
    pub deletion: i64,
}

impl Cursor {
    /// "EVENT.REACTION.DELETION": three non-negative integers.
    pub fn parse(s: &str) -> Option<Cursor> {
        let num = |x: &str| (!x.is_empty() && x.chars().all(|c| c.is_ascii_digit())).then(|| x.parse().ok()).flatten();
        let mut parts = s.split('.');
        let c = Cursor { event: num(parts.next()?)?, reaction: num(parts.next()?)?, deletion: num(parts.next()?)? };
        parts.next().is_none().then_some(c)
    }

    /// Each part the larger of the two.
    pub fn max(self, other: Cursor) -> Cursor {
        Cursor {
            event: self.event.max(other.event),
            reaction: self.reaction.max(other.reaction),
            deletion: self.deletion.max(other.deletion),
        }
    }
}

impl std::fmt::Display for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.event, self.reaction, self.deletion)
    }
}

pub struct Data {
    pub con: Connection,
    pub contacts: Vec<Contact>,
    by_id: HashMap<i64, usize>,
    pub self_id: i64,
    /// Viber 29.x keeps message fields in Events and reactions in their own table,
    /// Viber 27.x has Events (Type 0 message, 3 reaction) joined with Messages.
    merged: bool,
    chats: OnceCell<Vec<Chat>>,
    /// Tokens of messages that were edited (an edit is a separate event naming the original).
    edited: OnceCell<HashSet<i64>>,
    /// The history of a backup copy: messages marked "deleted in Viber" (ViberdbDeleted, spec 002
    /// FR-023) by EventID, with the time it was noticed (ms) and for whom.
    deleted: HashMap<i64, (i64, String)>,
}

impl Data {
    pub fn open(path: &Path, account_id: Option<&str>) -> Result<Data> {
        let con = db::open_ro(path)?;
        let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
        con.create_scalar_function("vdb_info_contains", 2, flags, |ctx| {
            let needle = db::text(ctx.get_raw(1));
            Ok(info_contains(ctx.get_raw(0), &needle))
        })?;
        con.create_scalar_function("vdb_contains", 2, flags, |ctx| {
            let needle = db::text(ctx.get_raw(1));
            Ok(contains(ctx.get_raw(0), &needle))
        })?;
        let mut contacts = Vec::new();
        let mut by_id = HashMap::new();
        {
            let mut st = con.prepare("select ContactID, Name, ClientName, Number from Contact")?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let Some(id) = db::json(r.get_ref(0)?).as_i64() else { continue };
                let name = clean(&db::text(r.get_ref(1)?));
                let name = if name.is_empty() { clean(&db::text(r.get_ref(2)?)) } else { name };
                let c = Contact { id, name, phone: db::text(r.get_ref(3)?) };
                match by_id.get(&id) {
                    Some(&i) => contacts[i] = c, // a repeated id replaces the earlier row
                    None => {
                        by_id.insert(id, contacts.len());
                        contacts.push(c);
                    }
                }
            }
        }
        let mut self_id = 1;
        if let Some(acc) = account_id {
            for c in &contacts {
                if c.phone.trim_start_matches('+') == acc {
                    self_id = c.id;
                }
            }
        }
        let merged = {
            let mut st = con.prepare("pragma table_info(Events)")?;
            let names: Vec<String> = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
            names.iter().any(|n| n == "MessageType")
        };
        let deleted = deletion_marks(&con)?;
        Ok(Data { con, contacts, by_id, self_id, merged, chats: OnceCell::new(), edited: OnceCell::new(), deleted })
    }

    /// Whether `table` has `column` (the layouts differ between Viber versions and test fixtures).
    fn has_column(&self, table: &str, column: &str) -> Result<bool> {
        let mut st = self.con.prepare(&format!("pragma table_info({table})"))?;
        let names: Vec<String> = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?;
        Ok(names.iter().any(|n| n == column))
    }

    /// 29.x: reactions have a table of their own (a minimal database may lack it).
    fn has_reactions(&self) -> Result<bool> {
        Ok(self.merged && self.has_column("Reactions", "ReactionID")?)
    }

    pub fn contact(&self, id: i64) -> Option<&Contact> {
        self.by_id.get(&id).map(|&i| &self.contacts[i])
    }

    pub fn contact_name(&self, id: &Value) -> String {
        match id.as_i64().and_then(|i| self.contact(i)) {
            Some(c) if !c.name.is_empty() => c.name.clone(),
            Some(c) => c.phone.clone(),
            None => String::new(),
        }
    }

    // --- chats --------------------------------------------------------------------------
    pub fn chats(&self) -> Result<&[Chat]> {
        if let Some(c) = self.chats.get() {
            return Ok(c);
        }
        let chats = self.load_chats()?;
        Ok(self.chats.get_or_init(|| chats))
    }

    #[expect(clippy::too_many_lines, reason = "R6: data.rs is cut into history/ and the record gets a type (R7)")]
    fn load_chats(&self) -> Result<Vec<Chat>> {
        let mut members: HashMap<i64, Vec<i64>> = HashMap::new();
        {
            let mut st = self.con.prepare("select ChatID, ContactID from ChatRelation")?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                if let (Some(chat), Some(contact)) =
                    (db::json(r.get_ref(0)?).as_i64(), db::json(r.get_ref(1)?).as_i64())
                {
                    members.entry(chat).or_default().push(contact);
                }
            }
        }
        let mut stats: HashMap<i64, (i64, Value, Value)> = HashMap::new();
        {
            let sql = format!(
                "select ChatID, count(*) n, min(TimeStamp) first, max(TimeStamp) last from {} e \
                 where {NOT_A_SHOWN_EDIT} group by ChatID",
                self.events_source(false)
            );
            let mut st = self.con.prepare(&sql)?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                if let Some(chat) = db::json(r.get_ref(0)?).as_i64() {
                    stats.insert(chat, (r.get(1)?, db::json(r.get_ref(2)?), db::json(r.get_ref(3)?)));
                }
            }
        }
        let mut out = Vec::new();
        // ChatInfo.Flags bit 4 marks a group (checked on 27.x and 29.x: every named chat has it, every
        // chat without it has exactly two members); groups without a name and with 0-1 members left
        // have only this mark
        let flags = if self.has_column("ChatInfo", "Flags")? { "Flags" } else { "0" };
        let mut st = self.con.prepare(&format!("select ChatID, Name, {flags} from ChatInfo"))?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let Some(id) = db::json(r.get_ref(0)?).as_i64() else { continue };
            let group_flag = db::json(r.get_ref(2)?).as_i64().is_some_and(|f| f & 4 != 0);
            let others: Vec<i64> = members
                .get(&id)
                .map(|m| m.iter().copied().filter(|&c| c != self.self_id).collect())
                .unwrap_or_default();
            let mut name = clean(&db::text(r.get_ref(1)?));
            let kind = if group_flag || !name.is_empty() || others.len() > 1 { "group" } else { "direct" };
            if name.is_empty() {
                let names: Vec<String> = others.iter().map(|&c| self.contact_name(&Value::from(c))).collect();
                name = names.join(", ");
                if name.is_empty() {
                    name = format!("chat {id}");
                }
            }
            let s = stats.get(&id);
            out.push(Chat {
                id,
                name,
                kind,
                members: others.len() + 1,
                phones: others.iter().filter_map(|&c| self.contact(c)).map(|c| c.phone.clone()).collect(),
                messages: s.map_or(0, |s| s.0),
                first: s.map(|s| ts_local(&s.1)).unwrap_or_default(),
                last: s.map(|s| ts_local(&s.2)).unwrap_or_default(),
            });
        }
        out.sort_by(|a, b| b.last.cmp(&a.last)); // stable: equal times keep the ChatInfo order
        Ok(out)
    }

    /// Chat by id, exact name, phone number of a direct chat, or a unique name substring.
    pub fn resolve_chat(&self, spec: &str) -> Result<Chat> {
        let chats = self.chats()?;
        if !spec.is_empty()
            && spec.chars().all(|c| c.is_ascii_digit())
            && spec.len() < 9
            && let Some(c) = spec.parse::<i64>().ok().and_then(|id| chats.iter().find(|c| c.id == id))
        {
            return Ok(c.clone());
        }
        let low = spec.to_lowercase();
        let exact: Vec<&Chat> = chats.iter().filter(|c| c.name.to_lowercase() == low).collect();
        if exact.len() == 1 {
            return Ok(exact[0].clone());
        }
        let digits: String = spec.chars().filter(char::is_ascii_digit).collect();
        if digits.len() >= 7 {
            let tail = &digits[digits.len().saturating_sub(9)..];
            let byphone: Vec<&Chat> =
                chats.iter().filter(|c| c.kind == "direct" && c.phones.iter().any(|p| p.ends_with(tail))).collect();
            if byphone.len() == 1 {
                return Ok(byphone[0].clone());
            }
        }
        let part: Vec<&Chat> = chats.iter().filter(|c| c.name.to_lowercase().contains(&low)).collect();
        if part.len() == 1 {
            return Ok(part[0].clone());
        }
        if part.is_empty() && exact.is_empty() {
            return fail(format!("no chat matches '{spec}'; see `viberdb chats`"));
        }
        let many = if exact.is_empty() { &part } else { &exact };
        let listing: Vec<String> =
            many.iter().take(20).map(|c| format!("  {}\t{}\t{} messages", c.id, c.name, c.messages)).collect();
        fail(format!("{} chats match '{spec}', use the id:\n{}", many.len(), listing.join("\n")))
    }

    // --- messages -----------------------------------------------------------------------
    /// Calls `each` for every message matching the query, in time order (or newest first).
    pub fn messages(&self, q: &Query<'_>, mut each: impl FnMut(Message) -> Result<()>) -> Result<()> {
        let mut wheres: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(ids) = q.chat_ids.filter(|ids| !ids.is_empty()) {
            wheres.push(format!("e.ChatID in ({})", vec!["?"; ids.len()].join(",")));
            args.extend(ids.iter().map(|&i| i.into()));
        }
        if let Some(since) = q.since.filter(|&t| t != 0) {
            wheres.push("e.TimeStamp >= ?".into());
            args.push(since.into());
        }
        if let Some(until) = q.until.filter(|&t| t != 0) {
            wheres.push("e.TimeStamp < ?".into());
            args.push(until.into());
        }
        if let Some(text) = q.text.filter(|t| !t.is_empty()) {
            let info = if q.meta { "vdb_contains" } else { "vdb_info_contains" };
            wheres.push(format!("(vdb_contains(e.Body, ?) or {info}(e.Info, ?))"));
            let needle = text.to_lowercase();
            args.push(needle.clone().into());
            args.push(needle.into());
        }
        // an edit is an event of its own (Info.edit.token names the original, which already shows the new
        // text): left out when the original is there
        wheres.push(NOT_A_SHOWN_EDIT.to_string());
        let mut sql = format!(
            // EventID breaks ties of the same time, so that --last N cuts where the full output does
            "select * from {} e where {} order by e.TimeStamp {dir}, e.EventID {dir}",
            self.events_source(q.reactions),
            if wheres.is_empty() { "1".to_string() } else { wheres.join(" and ") },
            dir = if q.newest_first { "desc" } else { "asc" }
        );
        if let Some(limit) = q.limit.filter(|&l| l != 0) {
            sql += &format!(" limit {limit}");
        }
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let edited = self.edited()?;
        let mut st = self.con.prepare(&sql)?;
        let mut rows = st.query(rusqlite::params_from_iter(args))?;
        while let Some(r) = rows.next()? {
            let cols: Vec<Value> = (0..12).map(|i| r.get_ref(i).map(db::json)).collect::<rusqlite::Result<_>>()?;
            let mut m = self.message(&cols, &names);
            let was_edited = m.get("token").and_then(Value::as_i64).is_some_and(|t| edited.contains(&t));
            m.insert("edited".into(), Value::Bool(was_edited));
            if let Some((noticed, scope)) = cols[0].as_i64().and_then(|id| self.deleted.get(&id))
                && field(&m, "type") != "reaction"
            {
                m.insert("deleted_in_viber".into(), Value::from(ts_local(&Value::from(*noticed))));
                m.insert("deleted_for".into(), Value::from(scope.clone()));
            }
            each(m)?;
        }
        Ok(())
    }

    /// Tokens of the messages that were edited.
    fn edited(&self) -> Result<&HashSet<i64>> {
        if let Some(e) = self.edited.get() {
            return Ok(e);
        }
        let sql = format!("select {EDIT_OF} t from {} e where t is not null", self.events_source(false));
        let mut st = self.con.prepare(&sql)?;
        let set = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<HashSet<i64>>>()?;
        Ok(self.edited.get_or_init(|| set))
    }

    /// Subquery with one row per message (and reaction) in the same columns for both schemas.
    fn events_source(&self, reactions: bool) -> String {
        match (self.merged, reactions) {
            (true, true) => format!("({} union all {})", Self::merged_messages(), self.merged_reactions()),
            (true, false) => format!("({})", Self::merged_messages()),
            (false, _) => format!(
                "(select e.EventID, e.TimeStamp, e.Direction, e.Type etype, e.ChatID, e.ContactID, e.Token, \
                 m.Type mtype, m.Body, m.Info, m.PayloadPath, m.ThumbnailPath \
                 from Events e left join Messages m on m.EventID = e.EventID \
                 where e.Type in ({}))",
                if reactions { "0, 3" } else { "0" }
            ),
        }
    }

    /// 29.x: the messages in the columns of events_source.
    fn merged_messages() -> String {
        format!(
            "select EventID, TimeStamp, Direction, {EVENT_MESSAGE} etype, ChatID, ContactID, Token, \
             MessageType mtype, Body, Info, PayloadPath, ThumbnailPath from Events"
        )
    }

    /// 29.x: the reactions in the columns of events_source (EventID is the ReactionID).
    fn merged_reactions(&self) -> String {
        format!(
            "select ReactionID EventID, TimeStamp, ContactID = {} Direction, {EVENT_REACTION} etype, ChatID, \
             ContactID, Token, null mtype, MessageToken Body, null Info, null PayloadPath, null ThumbnailPath \
             from Reactions",
            self.self_id
        )
    }

    // --- following the history (watch, events) -------------------------------------------
    /// The current end of the history: the last event and (29.x) the last reaction; the deletion part is
    /// that of the journal, not of the database (0 here).
    pub fn cursor(&self) -> Result<Cursor> {
        let max = |sql: &str| -> Result<i64> {
            Ok(self.con.query_row(sql, [], |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0))
        };
        let reaction = if self.has_reactions()? { max("select max(ReactionID) from Reactions")? } else { 0 };
        Ok(Cursor { event: max("select max(EventID) from Events")?, reaction, deletion: 0 })
    }

    /// What was recorded after `after`, in the order it was recorded, each with the cursor after it:
    /// messages, edits (with `edit_of`) and, with `reactions`, reactions.
    pub fn after(&self, after: Cursor, chat_ids: Option<&[i64]>, reactions: bool) -> Result<Vec<(Cursor, Message)>> {
        let chats = match chat_ids.filter(|ids| !ids.is_empty()) {
            Some(ids) => format!(" and e.ChatID in ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")),
            None => String::new(),
        };
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let rows = |src: String, from: i64| -> Result<Vec<(i64, Message)>> {
            let sql = format!("select * from {src} e where e.EventID > ?{chats} order by e.EventID");
            let mut st = self.con.prepare(&sql)?;
            let mut rows = st.query([from])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                let cols: Vec<Value> = (0..12).map(|i| r.get_ref(i).map(db::json)).collect::<rusqlite::Result<_>>()?;
                let mut m = self.message(&cols, &names);
                // new: changed later only by an edit of its own; an edit carries the new text
                let is_edit = m.contains_key("edit_of");
                m.insert("edited".into(), Value::Bool(is_edit));
                out.push((cols[0].as_i64().unwrap_or(0), m));
            }
            Ok(out)
        };
        let ts = |m: &Message| m.get("ts").and_then(Value::as_i64).unwrap_or(0);
        if !self.merged {
            // 27.x: reactions are events too, one sequence
            let all = rows(self.events_source(reactions), after.event)?;
            return Ok(all.into_iter().map(|(id, m)| (Cursor { event: id, ..after }, m)).collect());
        }
        let msgs = rows(format!("({})", Self::merged_messages()), after.event)?;
        let reacts = if reactions && self.has_reactions()? {
            rows(format!("({})", self.merged_reactions()), after.reaction)?
        } else {
            Vec::new()
        };
        // two sequences, each in the order of its ids, merged by time: the cursor of an item covers
        // everything before it in both
        let (mut i, mut j, mut at) = (0, 0, after);
        let mut out = Vec::with_capacity(msgs.len() + reacts.len());
        while i < msgs.len() || j < reacts.len() {
            let take_msg = j >= reacts.len() || (i < msgs.len() && ts(&msgs[i].1) <= ts(&reacts[j].1));
            if take_msg {
                at.event = msgs[i].0;
                out.push((at, msgs[i].1.clone()));
                i += 1;
            } else {
                at.reaction = reacts[j].0;
                out.push((at, reacts[j].1.clone()));
                j += 1;
            }
        }
        Ok(out)
    }

    /// The messages with these EventIDs (not reactions), by id: `watch` reports a call record that Viber
    /// changed as an `edited` event with its current content.
    pub fn by_event_ids(&self, ids: &[i64]) -> Result<HashMap<i64, Message>> {
        let mut out = HashMap::new();
        if ids.is_empty() {
            return Ok(out);
        }
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let sql = format!("select * from {} e where e.EventID in ({list})", self.events_source(false));
        let mut st = self.con.prepare(&sql)?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let cols: Vec<Value> = (0..12).map(|i| r.get_ref(i).map(db::json)).collect::<rusqlite::Result<_>>()?;
            out.insert(cols[0].as_i64().unwrap_or(0), self.message(&cols, &names));
        }
        Ok(out)
    }

    /// The name of a chat (as `chats` shows it).
    pub fn chat_name(&self, id: i64) -> Result<String> {
        Ok(self.chats()?.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default())
    }

    /// Columns: EventID, TimeStamp, Direction, etype, ChatID, ContactID, Token, mtype, Body, Info,
    /// PayloadPath, ThumbnailPath.
    #[expect(clippy::too_many_lines, reason = "R6: data.rs is cut into history/ and the record gets a type (R7)")]
    fn message(&self, c: &[Value], chat_names: &HashMap<i64, String>) -> Message {
        let [_, ts, direction, etype, chat_id, contact_id, token, mtype, body, info, payload, thumb] = c else {
            unreachable!("events_source has 12 columns")
        };
        let info: Map<String, Value> = match info.as_str().filter(|s| !s.is_empty()).map(serde_json::from_str) {
            Some(Ok(Value::Object(m))) => m,
            _ => Map::new(),
        };
        let fi = match info.get("fileInfo") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let kind = if etype.as_i64() == Some(EVENT_REACTION) {
            "reaction".to_string()
        } else {
            mtype.as_i64().and_then(message_type).map_or_else(
                || if mtype.is_null() { "unknown".into() } else { format!("type{}", plain(mtype)) },
                str::to_string,
            )
        };
        let body = if truthy(body) { plain(body) } else { String::new() };
        let get = |k: &str| info.get(k).cloned().unwrap_or(Value::from(""));
        let text = match kind.as_str() {
            "contact" => {
                Value::from(format!("{} {}", plain(&get("Name")), plain(&get("PhoneNumber"))).trim().to_string())
            }
            "reaction" => Value::from(format!("reaction to message {body}")),
            "deleted" | "service" | "voice" | "call" => Value::from(""),
            "link" if body.is_empty() => get("URL"),
            _ => Value::from(body.clone()),
        };
        let quote = match info.get("quote") {
            Some(Value::Object(m)) => Some(m),
            _ => None,
        };
        let from_quote = |k: &str| quote.and_then(|q| q.get(k)).cloned().unwrap_or(Value::Null);
        let outgoing = direction.as_f64() == Some(1.0);
        let chat_name = chat_id.as_i64().and_then(|i| chat_names.get(&i)).cloned().unwrap_or_default();
        let sender_phone = if outgoing {
            String::new()
        } else {
            contact_id.as_i64().and_then(|i| self.contact(i)).map(|c| c.phone.clone()).unwrap_or_default()
        };
        let path_or_empty = |v: &Value| if truthy(v) { v.clone() } else { Value::from("") };

        let mut m = Map::new();
        m.insert("time".into(), Value::from(ts_local(ts)));
        m.insert("ts".into(), ts.clone());
        m.insert("chat_id".into(), chat_id.clone());
        m.insert("chat".into(), Value::from(chat_name));
        m.insert("outgoing".into(), Value::Bool(outgoing));
        m.insert("sender".into(), Value::from(if outgoing { "me".to_string() } else { self.contact_name(contact_id) }));
        m.insert("sender_phone".into(), Value::from(sender_phone));
        m.insert("type".into(), Value::from(kind));
        m.insert("text".into(), text);
        m.insert("token".into(), token.clone());
        m.insert("reply_to".into(), from_quote("token"));
        m.insert("reply_text".into(), from_quote("text"));
        m.insert("file_name".into(), fi.get("FileName").cloned().unwrap_or(Value::from("")));
        m.insert("file_size".into(), fi.get("FileSize").cloned().unwrap_or(Value::Null));
        m.insert("file_md5".into(), Value::from(md5_hex(fi.get("FileHash"))));
        m.insert("payload_path".into(), path_or_empty(payload));
        m.insert("thumbnail_path".into(), path_or_empty(thumb));
        // an edit (shown when its original is not in the history, and by watch): the token it changes
        if let Some(t) = info.get("edit").and_then(|e| e.get("token")) {
            m.insert("edit_of".into(), t.clone());
        }
        m
    }
}

/// The marks "deleted in Viber" of the history of a backup copy; none in other databases.
fn deletion_marks(con: &Connection) -> Result<HashMap<i64, (i64, String)>> {
    let exists: i64 = con.query_row(
        "select count(*) from sqlite_master where type = 'table' and name = 'ViberdbDeleted'",
        [],
        |r| r.get(0),
    )?;
    if exists == 0 {
        return Ok(HashMap::new());
    }
    let mut st = con.prepare("select EventID, Noticed, DeletedFor from ViberdbDeleted")?;
    let marks = st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?;
    Ok(marks)
}

/// A string field of a message ("" when absent or not a string).
pub fn field<'a>(m: &'a Message, k: &str) -> &'a str {
    m.get(k).and_then(Value::as_str).unwrap_or("")
}

pub fn has_file(m: &Message) -> bool {
    ["payload_path", "file_name", "thumbnail_path"].iter().any(|k| m.get(*k).is_some_and(truthy))
}

/// The size of the file of a message (fileInfo.FileSize, a number or a string), if known.
pub fn file_size(m: &Message) -> Option<u64> {
    match m.get("file_size") {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.parse().ok(),
        _ => None,
    }
}

/// The key of a message in a backup copy: its token, or `c<chat>-<time>` for a message without one.
pub fn message_key(m: &Message) -> String {
    match m.get("token").and_then(Value::as_i64).filter(|&t| t != 0) {
        Some(t) => t.to_string(),
        None => format!(
            "c{}-{}",
            m.get("chat_id").and_then(Value::as_i64).unwrap_or(0),
            m.get("ts").and_then(Value::as_i64).unwrap_or(0)
        ),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    File,
    Thumbnail,
    Missing,
}

impl Found {
    pub fn as_str(self) -> &'static str {
        match self {
            Found::File => "file",
            Found::Thumbnail => "thumbnail",
            Found::Missing => "missing",
        }
    }
}

/// Finds files of messages: the stored path, the same name in the downloads folders, the md5 of
/// fileInfo.FileHash among the downloads, the thumbnail (also inside a copied profile).
pub struct Attachments {
    dirs: Vec<PathBuf>,
    thumb_dir: PathBuf,
    /// a backup copy: its files by the key of the message (file, thumbnail); nothing else is looked at
    copy: Option<HashMap<String, CopyFiles>>,
    /// Downloaded files by size, listed once on first use.
    by_size: OnceCell<HashMap<u64, Vec<PathBuf>>>,
    /// md5 of the files hashed so far: only files of the size in question are read.
    hashed: RefCell<HashMap<PathBuf, Option<String>>>,
}

/// The file and the thumbnail of a message in a backup copy.
type CopyFiles = (Option<PathBuf>, Option<PathBuf>);

/// The file name of a stored path, also a Windows one (C:\\Users\\...\\file.jpg).
fn basename(p: &str) -> &str {
    p.rsplit(['/', '\\']).next().unwrap_or(p)
}

/// Files under `dir` at any depth, skipping hidden files and directories.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(t) = e.file_type() else { continue };
        let p = e.path();
        if t.is_dir() {
            walk(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

pub fn md5_file(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut h = Md5::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(hex(&h.finalize()))
}

impl Attachments {
    pub fn new(profile: &Profile, account: &Account) -> Attachments {
        Attachments::with_dirs(profile.downloads_dirs(), account.dir.join("Thumbnails"))
    }

    pub fn with_dirs(dirs: Vec<PathBuf>, thumb_dir: PathBuf) -> Attachments {
        Attachments { dirs, thumb_dir, copy: None, by_size: OnceCell::new(), hashed: RefCell::new(HashMap::new()) }
    }

    /// The files of a backup copy in `dir` (spec 002): only they are found.
    pub fn in_backup(dir: &Path, files: &[crate::backup::manifest::FileEntry]) -> Attachments {
        let mut copy: HashMap<String, CopyFiles> = HashMap::new();
        for f in files {
            let slot = copy.entry(f.key.clone()).or_default();
            let path = Some(crate::backup::manifest::path_in(dir, &f.path));
            match f.kind.as_str() {
                "file" => slot.0 = path,
                "thumbnail" => slot.1 = path,
                _ => {}
            }
        }
        Attachments { copy: Some(copy), ..Attachments::with_dirs(Vec::new(), PathBuf::new()) }
    }

    fn by_size(&self) -> &HashMap<u64, Vec<PathBuf>> {
        self.by_size.get_or_init(|| {
            let mut files = Vec::new();
            for d in &self.dirs {
                walk(d, &mut files);
            }
            let mut index: HashMap<u64, Vec<PathBuf>> = HashMap::new();
            for p in files {
                if let Ok(m) = fs::metadata(&p) {
                    index.entry(m.len()).or_default().push(p);
                }
            }
            index
        })
    }

    fn md5_of(&self, p: &Path) -> Option<String> {
        if let Some(h) = self.hashed.borrow().get(p) {
            return h.clone();
        }
        let h = md5_file(p);
        self.hashed.borrow_mut().insert(p.to_path_buf(), h.clone());
        h
    }

    /// A downloaded file with this md5; only files of `size` are hashed when the size is known.
    fn find_by_md5(&self, md5: &str, size: Option<u64>) -> Option<PathBuf> {
        let index = self.by_size();
        let candidates: Vec<&PathBuf> = match size {
            Some(size) => index.get(&size).map(|v| v.iter().collect()).unwrap_or_default(),
            None => index.values().flatten().collect(),
        };
        candidates.into_iter().find(|p| self.md5_of(p).as_deref() == Some(md5)).cloned()
    }

    /// (path, found); ("", Missing) when nothing is on disk.
    pub fn resolve(&self, m: &Message) -> (String, Found) {
        if let Some(copy) = &self.copy {
            return match copy.get(&message_key(m)) {
                Some((Some(f), _)) => (show(f), Found::File),
                Some((None, Some(t))) => (show(t), Found::Thumbnail),
                _ => (String::new(), Found::Missing),
            };
        }
        if let Some(f) = self.find_file(m) {
            return (show(&f), Found::File);
        }
        match self.find_thumbnail(m) {
            Some(t) => (show(&t), Found::Thumbnail),
            None => (String::new(), Found::Missing),
        }
    }

    /// The file of a message on disk: the stored path, the same name in the downloads folders, a
    /// download with its md5 (and size).
    pub fn find_file(&self, m: &Message) -> Option<PathBuf> {
        let p = field(m, "payload_path");
        if !p.is_empty() {
            if Path::new(p).is_file() {
                return Some(PathBuf::from(p));
            }
            for d in &self.dirs {
                let q = d.join(basename(p));
                if q.is_file() {
                    return Some(q);
                }
            }
        }
        let md5 = field(m, "file_md5");
        if md5.is_empty() {
            return None;
        }
        self.find_by_md5(md5, file_size(m))
    }

    /// The thumbnail of a message on disk: the stored path, or the same name in the thumbnails folder.
    pub fn find_thumbnail(&self, m: &Message) -> Option<PathBuf> {
        let t = field(m, "thumbnail_path");
        if t.is_empty() {
            return None;
        }
        [PathBuf::from(t), self.thumb_dir.join(basename(t))].into_iter().find(|q| q.is_file())
    }
}

#[cfg(test)]
pub mod fixtures {
    //! A small plain database in the Viber 29.x layout (message fields in Events).
    use super::*;

    pub const T0: i64 = 1765000000000;

    /// Contacts 1 (owner) and 2 (Alice), direct chat 10 between them; messages are
    /// (body, info JSON or None, payload path) tuples, one minute apart, all incoming.
    pub fn make_db(path: &Path, messages: &[(&str, Option<Value>, Option<&str>)]) {
        let con = Connection::open(path).unwrap();
        con.execute_batch(
            "create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
             create table ChatRelation(ChatID INT, ContactID INT);
             create table ChatInfo(ChatID INT, Name TEXT);
             create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                                 MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
             insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002');
             insert into ChatRelation values (10, 1), (10, 2);
             insert into ChatInfo values (10, '');",
        )
        .unwrap();
        for (i, (body, info, payload)) in messages.iter().enumerate() {
            let i = i64::try_from(i).unwrap();
            con.execute(
                "insert into Events values (?, ?, 0, 10, 2, ?, ?, ?, ?, ?, '')",
                rusqlite::params![
                    i + 1,
                    T0 + i * 60000,
                    1000 + i,
                    if payload.is_some() { 11 } else { 1 },
                    body,
                    info.as_ref().map(std::string::ToString::to_string),
                    payload.unwrap_or(""),
                ],
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::make_db;
    use super::*;
    use serde_json::json;

    fn found(data: &Data, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        data.messages(&Query { text: Some(text), ..Default::default() }, |m| {
            out.push(field(&m, "text").to_string());
            Ok(())
        })
        .unwrap();
        out.sort();
        out
    }

    #[test]
    fn search_is_case_insensitive_beyond_ascii_and_literal() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        let texts = ["Привет, как дела?", "ПРИВЕТ", "hello", "a_b", "axb", "100%", "1000"];
        make_db(&db, &texts.iter().map(|t| (*t, None, None)).collect::<Vec<_>>());
        let data = Data::open(&db, None).unwrap();
        assert_eq!(found(&data, "привет"), ["ПРИВЕТ", "Привет, как дела?"]);
        assert_eq!(found(&data, "HELLO"), ["hello"]);
        assert_eq!(found(&data, "a_b"), ["a_b"]);
        assert_eq!(found(&data, "100%"), ["100%"]);
    }

    #[test]
    fn search_in_metadata_fields_not_keys() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make_db(
            &db,
            &[
                ("", Some(json!({"fileInfo": {"FileName": "Report.pdf", "FileHash": "x"}})), Some("/x/Report.pdf")),
                ("see this", Some(json!({"quote": {"text": "the report is late"}})), None),
                ("", Some(json!({"Name": "Иван", "PhoneNumber": "+375291112233"})), None),
            ],
        );
        let data = Data::open(&db, None).unwrap();
        let found = |text: &str, meta: bool| {
            let mut n = 0;
            data.messages(&Query { text: Some(text), meta, ..Default::default() }, |_| {
                n += 1;
                Ok(())
            })
            .unwrap();
            n
        };
        assert_eq!(found("report", false), 1); // the file name, not the quote of a reply
        assert_eq!(found("иван", false), 1);
        assert_eq!(found("291112233", false), 1);
        assert_eq!(found("fileinfo", false), 0); // JSON keys do not match
        assert_eq!(found("fileinfo", true), 1);
        assert_eq!(found("report", true), 2);
    }

    #[test]
    fn attachment_by_md5_reads_only_files_of_its_size() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir_all(downloads.join("sub")).unwrap();
        fs::write(downloads.join("sub").join("renamed.jpg"), "photo").unwrap();
        fs::write(downloads.join("big.mp4"), "a much longer video file").unwrap();
        fs::write(downloads.join("other.txt"), "other").unwrap(); // same size, other content
        fs::write(downloads.join(".hidden"), "photo").unwrap();
        let att = Attachments::with_dirs(vec![downloads.clone()], d.path().join("Thumbnails"));
        let md5 = md5_file(&downloads.join("sub").join("renamed.jpg")).unwrap();
        let mut m = Message::new();
        m.insert("payload_path".into(), json!("/elsewhere/photo.jpg"));
        m.insert("file_md5".into(), json!(md5));
        m.insert("file_size".into(), json!(5));
        let (path, found) = att.resolve(&m);
        assert_eq!((path, found), (show(&downloads.join("sub").join("renamed.jpg")), Found::File));
        assert!(att.hashed.borrow().len() <= 2); // the two files of 5 bytes, never the video
        m.insert("file_size".into(), json!(7));
        assert_eq!(att.resolve(&m).1, Found::Missing);
    }

    #[test]
    fn same_time_messages_keep_one_order() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make_db(&db, &[("first", None, None), ("second", None, None), ("third", None, None)]);
        // all three at the same millisecond, written in an order the table does not keep
        let con = Connection::open(&db).unwrap();
        con.execute_batch(
            "update Events set TimeStamp = 1765000000000; create index e_rev on Events(TimeStamp, EventID desc);",
        )
        .unwrap();
        drop(con);
        let data = Data::open(&db, None).unwrap();
        let texts = |q: &Query| {
            let mut v = Vec::new();
            data.messages(q, |m| {
                v.push(field(&m, "text").to_string());
                Ok(())
            })
            .unwrap();
            v
        };
        assert_eq!(texts(&Query::default()), ["first", "second", "third"]);
        let last = Query { limit: Some(1), newest_first: true, ..Default::default() };
        assert_eq!(texts(&last), ["third"], "--last 1 is the last of the full output");
    }

    #[test]
    fn md5_hex_of_file_hash() {
        assert_eq!(md5_hex(Some(&json!("AAECAwQFBgcICQoLDA0ODw=="))), "000102030405060708090a0b0c0d0e0f");
        for bad in [json!("not base64!"), json!("AAE"), json!(null), json!(""), json!(5)] {
            assert_eq!(md5_hex(Some(&bad)), "");
        }
    }

    #[test]
    fn message_record() {
        let d = tempfile::tempdir().unwrap();
        // characters that break a file: URI; "?" is not allowed in Windows file names
        let db = d.path().join(if cfg!(windows) { "my #1 100%.db" } else { "my #1? 100%.db" });
        make_db(
            &db,
            &[(
                "",
                Some(json!({"fileInfo": {"FileName": "a.jpg", "FileHash": "%%%", "FileSize": 3}})),
                Some("/x/a.jpg"),
            )],
        );
        let data = Data::open(&db, Some("375000000001")).unwrap();
        let mut got = Vec::new();
        data.messages(&Query::default(), |m| {
            got.push(m);
            Ok(())
        })
        .unwrap();
        let keys: Vec<&str> = got[0].keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "time",
                "ts",
                "chat_id",
                "chat",
                "outgoing",
                "sender",
                "sender_phone",
                "type",
                "text",
                "token",
                "reply_to",
                "reply_text",
                "file_name",
                "file_size",
                "file_md5",
                "payload_path",
                "thumbnail_path",
                "edited"
            ]
        );
        let m = &got[0];
        assert_eq!((field(m, "type"), field(m, "file_name"), field(m, "file_md5")), ("file", "a.jpg", ""));
        assert_eq!((field(m, "sender"), field(m, "chat")), ("Alice", "Alice"));
        assert_eq!(m["file_size"], json!(3));
    }

    #[test]
    fn parse_time_formats() {
        assert!(parse_time("2026-11-01").is_ok());
        assert_eq!(parse_time("2026-11-01 12:30").unwrap() + 15000, parse_time("2026-11-01 12:30:15").unwrap());
        assert!(parse_time("01.11.2026").is_err());
    }
}

#[cfg(test)]
mod schema_tests {
    //! The same history in both layouts: Viber 27.x (Events + Messages, reactions as Events.Type 3)
    //! and Viber 29.x (message fields in Events, reactions in Reactions).
    use super::*;
    use serde_json::json;

    const T0: i64 = 1765000000000;

    /// (event id, minute, direction, chat, contact, token, message type, body, info)
    type Row = (i64, i64, i64, i64, i64, i64, i64, &'static str, Option<Value>);

    fn rows() -> Vec<Row> {
        vec![
            (1, 0, 0, 10, 2, 101, 1, "hi", None),
            (2, 1, 1, 10, 1, 102, 1, "hello", Some(json!({"quote": {"token": 101, "text": "hi"}}))),
            (3, 2, 0, 10, 2, 103, 10, "", Some(json!({"Name": "Bob", "PhoneNumber": "+375000000003"}))),
            (4, 3, 0, 10, 2, 104, 9, "", Some(json!({"URL": "https://example.org"}))),
            (5, 4, 0, 10, 2, 105, 66, "gone", None),
            (6, 5, 0, 10, 2, 106, 99, "", None),
            (7, 6, 0, 20, 3, 107, 1, "family news", None),
            (8, 7, 0, 30, 4, 108, 1, "yo", None),
            // an edit of message 2: the original already shows the new text, so the edit is left out
            (9, 10, 1, 10, 1, 109, 1, "hello!", Some(json!({"edit": {"token": 102}}))),
            // an edit of a message that is not in the history: kept, it is all there is
            (10, 11, 0, 30, 4, 110, 1, "yo!", Some(json!({"edit": {"token": 999}}))),
            // a message deleted for everyone
            (11, 12, 0, 30, 4, 111, 72, "", None),
        ]
    }

    /// (reaction id, minute, chat, contact, token, token of the liked message)
    const REACTIONS: [(i64, i64, i64, i64, i64, i64); 2] = [(51, 8, 10, 2, 201, 102), (52, 9, 20, 1, 202, 107)];

    const COMMON: &str = "
        create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
        create table ChatRelation(ChatID INT, ContactID INT);
        create table ChatInfo(ChatID INT, Name TEXT, Flags INT);
        insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002'),
                                   (3, '', 'Bobby', '+375000000003'), (4, '', '', '+375000000004');
        insert into ChatRelation values (10, 1), (10, 2), (20, 1), (20, 2), (20, 3), (30, 1), (30, 4),
                                        (40, 1), (40, 2), (50, 1), (50, 3);
        insert into ChatRelation values (60, 1), (60, 3);
        insert into ChatInfo values (10, '', 0), (20, 'Family', 4), (30, '', 0), (40, 'Family trip', 4), (50, '', 0),
                                    (60, '', 4);";

    fn layout_27(path: &Path) {
        let con = Connection::open(path).unwrap();
        con.execute_batch(COMMON).unwrap();
        con.execute_batch(
            "create table Events(EventID INT, TimeStamp INT, Direction INT, Type INT, ChatID INT, ContactID INT, Token INT);
             create table Messages(EventID INT, Type INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);",
        )
        .unwrap();
        for (id, min, dir, chat, contact, token, mtype, body, info) in rows() {
            con.execute(
                "insert into Events values (?, ?, ?, 0, ?, ?, ?)",
                rusqlite::params![id, T0 + min * 60000, dir, chat, contact, token],
            )
            .unwrap();
            con.execute(
                "insert into Messages values (?, ?, ?, ?, '', '')",
                rusqlite::params![id, mtype, body, info.map(|v| v.to_string())],
            )
            .unwrap();
        }
        for (id, min, chat, contact, token, liked) in REACTIONS {
            let dir = i64::from(contact == 1);
            con.execute(
                "insert into Events values (?, ?, ?, 3, ?, ?, ?)",
                rusqlite::params![id, T0 + min * 60000, dir, chat, contact, token],
            )
            .unwrap();
            con.execute(
                "insert into Messages values (?, null, ?, null, '', '')",
                rusqlite::params![id, liked.to_string()],
            )
            .unwrap();
        }
    }

    fn layout_29(path: &Path) {
        let con = Connection::open(path).unwrap();
        con.execute_batch(COMMON).unwrap();
        con.execute_batch(
            "create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                                 MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
             create table Reactions(ReactionID INT, TimeStamp INT, ChatID INT, ContactID INT, Token INT, MessageToken INT);",
        )
        .unwrap();
        for (id, min, dir, chat, contact, token, mtype, body, info) in rows() {
            con.execute(
                "insert into Events values (?, ?, ?, ?, ?, ?, ?, ?, ?, '', '')",
                rusqlite::params![
                    id,
                    T0 + min * 60000,
                    dir,
                    chat,
                    contact,
                    token,
                    mtype,
                    body,
                    info.map(|v| v.to_string())
                ],
            )
            .unwrap();
        }
        for (id, min, chat, contact, token, liked) in REACTIONS {
            con.execute(
                "insert into Reactions values (?, ?, ?, ?, ?, ?)",
                rusqlite::params![id, T0 + min * 60000, chat, contact, token, liked],
            )
            .unwrap();
        }
    }

    /// Runs `check` on the history in both layouts.
    fn both(check: impl Fn(&Data, &str)) {
        for (name, make) in [("27.x", layout_27 as fn(&Path)), ("29.x", layout_29)] {
            let d = tempfile::tempdir().unwrap();
            let db = d.path().join("plain.db");
            make(&db);
            check(&Data::open(&db, Some("375000000001")).unwrap(), name);
        }
    }

    fn messages(data: &Data, chat: i64, reactions: bool) -> Vec<Message> {
        let mut out = Vec::new();
        data.messages(&Query { chat_ids: Some(&[chat]), reactions, ..Default::default() }, |m| {
            out.push(m);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn chats_names_kinds_counts() {
        both(|data, layout| {
            let chats = data.chats().unwrap();
            let get = |id: i64| chats.iter().find(|c| c.id == id).unwrap();
            assert_eq!((get(10).name.as_str(), get(10).kind, get(10).messages), ("Alice", "direct", 6), "{layout}");
            assert_eq!((get(20).name.as_str(), get(20).kind, get(20).members), ("Family", "group", 3), "{layout}");
            assert_eq!((get(30).name.as_str(), get(30).kind), ("+375000000004", "direct"), "{layout}"); // no name: phone
            assert_eq!((get(50).name.as_str(), get(50).messages, get(50).last.as_str()), ("Bobby", 0, ""), "{layout}");
            let order: Vec<i64> = chats.iter().map(|c| c.id).take(3).collect();
            assert_eq!(order, [30, 20, 10], "{layout}: newest first");
            assert_eq!(get(20).phones, ["+375000000002", "+375000000003"], "{layout}");
            // a group without a name where only one other member is left: the flag says group
            assert_eq!((get(60).kind, get(60).name.as_str()), ("group", "Bobby"), "{layout}");
            assert_eq!(get(50).kind, "direct", "{layout}: the same members without the flag");
        });
    }

    #[test]
    fn message_types_and_fields() {
        both(|data, layout| {
            let m = messages(data, 10, false);
            let kinds: Vec<&str> = m.iter().map(|m| field(m, "type")).collect();
            assert_eq!(kinds, ["text", "text", "contact", "link", "deleted", "type99"], "{layout}");
            let texts: Vec<&str> = m.iter().map(|m| field(m, "text")).collect();
            assert_eq!(texts, ["hi", "hello", "Bob +375000000003", "https://example.org", "", ""], "{layout}");
            assert_eq!((field(&m[0], "sender"), field(&m[0], "sender_phone")), ("Alice", "+375000000002"), "{layout}");
            assert_eq!((m[1]["outgoing"].clone(), field(&m[1], "sender")), (json!(true), "me"), "{layout}");
            assert_eq!((m[1]["reply_to"].clone(), field(&m[1], "reply_text")), (json!(101), "hi"), "{layout}");
            assert_eq!(m[0]["reply_to"], Value::Null, "{layout}");
            assert_eq!(field(&messages(data, 20, false)[0], "sender"), "Bobby", "{layout}: ClientName");
        });
    }

    #[test]
    fn following_the_history() {
        both(|data, layout| {
            let after = |c: Cursor, chats: Option<&[i64]>| data.after(c, chats, true).unwrap();
            let all = after(Cursor::default(), None);
            assert_eq!(all.len(), 13, "{layout}: 11 events (with the edits) and 2 reactions");
            assert_eq!(all.last().unwrap().0, data.cursor().unwrap(), "{layout}: the last cursor is the end");
            // from the cursor of any item: exactly the items after it
            for (k, (c, _)) in all.iter().enumerate() {
                assert_eq!(after(*c, None).len(), all.len() - k - 1, "{layout}: after item {k}");
            }
            let edit = all.iter().find(|(_, m)| m.contains_key("edit_of")).unwrap();
            assert_eq!((field(&edit.1, "text"), edit.1["edit_of"].clone()), ("hello!", json!(102)), "{layout}");
            let kinds: Vec<&str> = all.iter().map(|(_, m)| field(m, "type")).collect();
            assert_eq!(kinds.iter().filter(|k| **k == "reaction").count(), 2, "{layout}");
            let family = after(Cursor::default(), Some(&[20]));
            assert!(family.iter().all(|(_, m)| m["chat_id"] == json!(20)), "{layout}");
            assert_eq!(family.len(), 2, "{layout}: a message and a reaction");
            assert!(
                data.after(Cursor::default(), None, false).unwrap().iter().all(|(_, m)| field(m, "type") != "reaction")
            );
        });
    }

    #[test]
    fn deletions_are_noticed() {
        // the rows of every page: as if every page of the database changed (deletions.rs takes them from
        // the pages a sync replaces)
        for (name, make) in [("27.x", layout_27 as fn(&Path)), ("29.x", layout_29)] {
            let d = tempfile::tempdir().unwrap();
            let db = d.path().join("plain.db");
            make(&db);
            let con = Connection::open(&db).unwrap();
            let rowids: std::collections::BTreeSet<i64> = con
                .prepare("select rowid from Events")
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .map(|r| r.unwrap())
                .collect();
            let before = crate::deletions::before(&db, &rowids).unwrap();
            assert_eq!(before.len(), 11, "{name}: the messages, not the reactions");
            let table = if name == "27.x" { "Messages" } else { "Events" };
            let code = if name == "27.x" { "Type" } else { "MessageType" };
            con.execute(&format!("update {table} set {code} = 72, Body = null where EventID = 8"), []).unwrap();
            con.execute(&format!("delete from {table} where EventID in (7, 10)"), []).unwrap();
            con.execute("delete from Events where EventID in (7, 10)", []).unwrap();
            drop(con);
            let gone = crate::deletions::after(&db, &before).unwrap();
            let got: Vec<(i64, &str, Value)> = gone.iter().map(|g| (g.chat_id, g.kind, g.token.clone())).collect();
            // 10 is an edit: its row going away is no deletion; 11 was deleted for everyone before
            assert_eq!(got, [(20, "me", json!(107)), (30, "everyone", json!(108))], "{name}");
            assert_eq!(gone[0].event_id, 7, "{name}");
            assert!(crate::deletions::after(&db, &crate::deletions::before(&db, &rowids).unwrap()).unwrap().is_empty());
        }
    }

    #[test]
    fn edits_and_deletions() {
        both(|data, layout| {
            let m = messages(data, 10, false);
            let edits: Vec<(&str, bool)> =
                m.iter().filter(|m| m["edited"] == json!(true)).map(|m| (field(m, "text"), true)).collect();
            assert_eq!(edits, [("hello", true)], "{layout}: the original is marked");
            assert!(m.iter().all(|m| field(m, "text") != "hello!"), "{layout}: the edit event is left out");
            let chat30 = messages(data, 30, false);
            let other: Vec<(&str, &str)> = chat30.iter().map(|m| (field(m, "type"), field(m, "text"))).collect();
            assert_eq!(other, [("text", "yo"), ("text", "yo!"), ("deleted", "")], "{layout}");
        });
    }

    #[test]
    fn reactions_only_when_asked() {
        both(|data, layout| {
            let plain = messages(data, 10, false);
            assert!(plain.iter().all(|m| field(m, "type") != "reaction"), "{layout}");
            let with = messages(data, 10, true);
            let r = with.last().unwrap();
            assert_eq!(
                (field(r, "type"), field(r, "text"), field(r, "sender")),
                ("reaction", "reaction to message 102", "Alice"),
                "{layout}"
            );
            assert_eq!(r["outgoing"], json!(false), "{layout}");
            let own = messages(data, 20, true);
            let r = own.last().unwrap();
            assert_eq!(
                (field(r, "type"), field(r, "sender"), r["outgoing"].clone()),
                ("reaction", "me", json!(true)),
                "{layout}"
            );
        });
    }

    #[test]
    fn chat_by_id_name_phone_or_part() {
        both(|data, layout| {
            let id = |spec: &str| data.resolve_chat(spec).map(|c| c.id).map_err(|e| e.to_string());
            assert_eq!(id("10"), Ok(10), "{layout}");
            assert_eq!(id("family"), Ok(20), "{layout}: exact name wins over a longer one");
            assert_eq!(id("trip"), Ok(40), "{layout}");
            assert_eq!(id("+375 00 000 0004"), Ok(30), "{layout}: phone of a direct chat");
            let many = id("fam").unwrap_err();
            assert!(many.starts_with("2 chats match 'fam', use the id:"), "{layout}: {many}");
            assert!(id("nobody").unwrap_err().starts_with("no chat matches"), "{layout}");
        });
    }
}
