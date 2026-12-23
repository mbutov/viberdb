//! The history of an account in a backup copy (spec 002, research R2, R4 - R6): a page copy of the cache
//! of the account, turned into the history of the copy. Viber's triggers are dropped (the copy is not a
//! Viber database, and they would change other tables while rows are carried over), the tables of
//! viberdb are added, and the rows of the previous history that the profile no longer has are carried
//! over.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use rusqlite::Connection;

use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::codes::{COMMUNITY, DELETED_FOR_EVERYONE, PIN};
use crate::viber::schema::{columns, family, version as schema_version, viber_version};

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

/// The schema and the Viber version of a database file.
pub fn describe(path: &Path) -> Result<(Option<i64>, Option<String>)> {
    let con = sqlite::open_ro(path)?;
    Ok((schema_version(&con, "main"), viber_version(&con, "main")))
}

/// Every message of the history (Events, schema 83) as translated by viberdb from `schema`, unless it
/// has an origin already.
fn mark_translated(con: &Connection, schema: Option<i64>) -> Result<()> {
    con.execute(
        "insert or ignore into ViberdbOrigin (EventID, Token, Schema, Profile) select EventID, Token, ?1, 1 from Events",
        [schema],
    )?;
    Ok(())
}

/// The layout of the history tables: Viber 29.x keeps the message in Events (MessageType), 27.x in
/// Messages joined by EventID (Events.Type 0 messages, 3 reactions).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layout {
    Merged,
    Split,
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
        let int = |i: usize| -> rusqlite::Result<Option<i64>> { Ok(sqlite::json(r.get_ref(i)?).as_i64()) };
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

fn has_table(con: &Connection, schema: &str, table: &str) -> Result<bool> {
    Ok(!columns(con, schema, table)?.is_empty())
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

/// How a chat is recognized in another numbering: a group or community by its token, a direct chat by
/// the other person (research R4).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
enum ChatKey {
    Token(String),
    Direct(i64),
    Other,
}

/// Contacts and chats of one side (main: the profile, old: the previous history).
#[derive(Default)]
struct Side {
    /// ContactID -> the keys that name a person (Viber keeps each unique): MID, EncryptedMID, the digits
    /// of Number, in this order; empty for a contact without any
    contacts: BTreeMap<i64, Vec<String>>,
    by_identity: HashMap<String, i64>,
    chats: BTreeMap<i64, ChatKey>,
    members: HashMap<i64, BTreeSet<i64>>,
    communities: HashSet<i64>,
}

/// `expr` if the table has the column, else null.
fn column_or_null(cols: &[String], name: &str) -> String {
    if cols.iter().any(|c| c == name) { format!("\"{name}\"") } else { "null".into() }
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn load_side(con: &Connection, schema: &str, phone: &str) -> Result<Side> {
    let mut side = Side::default();
    let self_id = load_contacts(con, schema, phone, &mut side)?;
    side.members = load_members(con, schema)?;
    load_chats(con, schema, self_id, &mut side)?;
    Ok(side)
}

/// The contacts of a side and their keys; returns the ContactID of the owner (the contact with the
/// number of the account, else 1).
fn load_contacts(con: &Connection, schema: &str, phone: &str, side: &mut Side) -> Result<i64> {
    let cols = columns(con, schema, "Contact")?;
    let mut self_id = 1;
    let sql = format!(
        "select ContactID, {}, {}, {} from {schema}.Contact",
        column_or_null(&cols, "MID"),
        column_or_null(&cols, "EncryptedMID"),
        column_or_null(&cols, "Number")
    );
    let mut st = con.prepare(&sql)?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
        let (mid, encrypted, number) =
            (sqlite::text(r.get_ref(1)?), sqlite::text(r.get_ref(2)?), digits(&sqlite::text(r.get_ref(3)?)));
        let keys: Vec<String> = [("m", mid), ("e", encrypted), ("n", number.clone())]
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| format!("{k}:{v}"))
            .collect();
        if !number.is_empty() && number == digits(phone) {
            self_id = id;
        }
        for k in &keys {
            side.by_identity.entry(k.clone()).or_insert(id);
        }
        side.contacts.insert(id, keys);
    }
    Ok(self_id)
}

/// ChatID -> its members.
fn load_members(con: &Connection, schema: &str) -> Result<HashMap<i64, BTreeSet<i64>>> {
    let mut members: HashMap<i64, BTreeSet<i64>> = HashMap::new();
    let mut st = con.prepare(&format!("select ChatID, ContactID from {schema}.ChatRelation"))?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        if let (Some(chat), Some(contact)) =
            (sqlite::json(r.get_ref(0)?).as_i64(), sqlite::json(r.get_ref(1)?).as_i64())
        {
            members.entry(chat).or_default().insert(contact);
        }
    }
    Ok(members)
}

/// The chats of a side with their keys, and its communities; the members are loaded already.
fn load_chats(con: &Connection, schema: &str, self_id: i64, side: &mut Side) -> Result<()> {
    let cols = columns(con, schema, "ChatInfo")?;
    let sql = format!(
        "select ChatID, {}, {}, {} from {schema}.ChatInfo",
        column_or_null(&cols, "Token"),
        column_or_null(&cols, "Flags"),
        column_or_null(&cols, "PGType")
    );
    let mut st = con.prepare(&sql)?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
        let token = sqlite::text(r.get_ref(1)?);
        let group = sqlite::json(r.get_ref(2)?).as_i64().is_some_and(|f| f & 4 != 0);
        if sqlite::json(r.get_ref(3)?).as_i64() == Some(COMMUNITY) {
            side.communities.insert(id);
        }
        let others: Vec<i64> =
            side.members.get(&id).map(|m| m.iter().copied().filter(|&c| c != self_id).collect()).unwrap_or_default();
        side.chats.insert(id, chat_key(token, group, &others));
    }
    Ok(())
}

/// A group or community by its token, a direct chat by the only other member.
fn chat_key(token: String, group: bool, others: &[i64]) -> ChatKey {
    if !token.is_empty() && token != "0" {
        ChatKey::Token(token)
    } else if !group && others.len() == 1 {
        ChatKey::Direct(others[0])
    } else {
        ChatKey::Other
    }
}

/// Gives out ids for rows carried over whose own id is taken: negative ones, which Viber never uses
/// (its ids are AUTOINCREMENT), so they stay the same from run to run.
struct Ids {
    used: HashSet<i64>,
    next: i64,
}

impl Ids {
    fn new(used: HashSet<i64>) -> Ids {
        let next = used.iter().copied().min().unwrap_or(0).min(0) - 1;
        Ids { used, next }
    }

    /// `own` when it is free, else a new negative id.
    fn take(&mut self, own: i64) -> i64 {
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

/// Old id -> id in the new history for every contact and chat of the previous history, and which of
/// them are carried over (not in the profile).
struct Mapping {
    contacts: BTreeMap<i64, i64>,
    kept_contacts: BTreeMap<i64, i64>,
    chats: BTreeMap<i64, i64>,
    kept_chats: BTreeMap<i64, i64>,
}

impl Mapping {
    /// The id of a chat of the previous history in the new one.
    fn chat(&self, old: i64) -> i64 {
        self.chats.get(&old).copied().unwrap_or(old)
    }
}

fn map_sides(old: &Side, new: &Side) -> Mapping {
    let mut m = Mapping {
        contacts: BTreeMap::new(),
        kept_contacts: BTreeMap::new(),
        chats: BTreeMap::new(),
        kept_chats: BTreeMap::new(),
    };
    let mut contact_ids = Ids::new(new.contacts.keys().copied().collect());
    for (&id, keys) in &old.contacts {
        // the same person by any of the keys (each is unique in Viber), else the same id without keys
        let found = match keys.is_empty() {
            false => keys.iter().find_map(|k| new.by_identity.get(k).copied()),
            true => new.contacts.get(&id).is_some_and(Vec::is_empty).then_some(id),
        };
        let to = found.unwrap_or_else(|| {
            let to = contact_ids.take(id);
            m.kept_contacts.insert(id, to);
            to
        });
        m.contacts.insert(id, to);
    }
    let mut index: HashMap<&ChatKey, i64> = HashMap::new();
    for (id, key) in &new.chats {
        if *key != ChatKey::Other {
            index.entry(key).or_insert(*id);
        }
    }
    let mut chat_ids = Ids::new(new.chats.keys().copied().collect());
    for (&id, key) in &old.chats {
        let key = match key {
            ChatKey::Direct(c) => ChatKey::Direct(m.contacts.get(c).copied().unwrap_or(*c)),
            other => other.clone(),
        };
        let found = match key {
            ChatKey::Other => (new.chats.get(&id) == Some(&ChatKey::Other)).then_some(id),
            ref k => index.get(k).copied(),
        };
        let to = found.unwrap_or_else(|| {
            let to = chat_ids.take(id);
            m.kept_chats.insert(id, to);
            to
        });
        m.chats.insert(id, to);
    }
    m
}

/// A temporary table `temp.<name>(old, new)` with the pairs.
fn temp_map<'a>(con: &Connection, name: &str, pairs: impl IntoIterator<Item = (&'a i64, &'a i64)>) -> Result<()> {
    con.execute_batch(&format!(
        "drop table if exists temp.{name}; create temp table {name}(old INTEGER PRIMARY KEY, new INTEGER);"
    ))?;
    let mut st = con.prepare(&format!("insert or replace into temp.{name} values (?1, ?2)"))?;
    for (o, n) in pairs {
        st.execute([o, n])?;
    }
    Ok(())
}

/// Columns of Contact that Viber keeps unique.
const UNIQUE_CONTACT_KEYS: [&str; 3] = ["MID", "EncryptedMID", "Number"];

/// Rows of a table to carry over: those of `old.<table>` whose `key` is in `temp.<pick>`, with `key` set
/// to the new id and the columns of `remap` translated through their temporary maps; with `ignore` a row
/// the profile has already stays as it is.
struct Carry<'a> {
    table: &'a str,
    key: &'a str,
    pick: &'a str,
    remap: &'a [(&'a str, &'a str)],
    ignore: bool,
}

/// Copies the rows `c` names into `main.<table>`; only the columns both tables have.
fn carry(con: &Connection, c: &Carry<'_>) -> Result<usize> {
    let Carry { table, key, pick, remap, ignore } = *c;
    let theirs = columns(con, "old", table)?;
    let cols: Vec<String> = columns(con, "main", table)?.into_iter().filter(|c| theirs.contains(c)).collect();
    if cols.is_empty() {
        return Ok(0);
    }
    let exprs: Vec<String> = cols
        .iter()
        .map(|c| match remap.iter().find(|(col, _)| col == c) {
            _ if c == key => "p.new".to_string(),
            // a unique key of a contact the profile gives to another one (an empty Number, say) is left out
            _ if table == "Contact" && UNIQUE_CONTACT_KEYS.contains(&c.as_str()) => format!(
                "case when o.\"{c}\" in (select \"{c}\" from main.Contact where \"{c}\" is not null) then null else o.\"{c}\" end"
            ),
            Some((_, map)) => format!("coalesce((select new from temp.{map} where old = o.\"{c}\"), o.\"{c}\")"),
            None => format!("o.\"{c}\""),
        })
        .collect();
    let names: Vec<String> = cols.iter().map(|c| format!("\"{c}\"")).collect();
    let sql = format!(
        "insert {}into main.\"{table}\" ({}) select {} from old.\"{table}\" o join temp.{pick} p on p.old = o.\"{key}\"",
        if ignore { "or ignore " } else { "" },
        names.join(", "),
        exprs.join(", ")
    );
    Ok(con.execute(&sql, [])?)
}

/// A number of rows as the i64 of the records.
fn count_of(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// A mark "deleted in Viber": when it was noticed (ms) and for whom.
type Mark = (i64, String);

/// What becomes of a message of the previous history.
enum Fate {
    /// the profile has it: its row stays
    Kept,
    /// the profile has it deleted for everyone: the previous content goes into its row (id in the profile)
    Replaced(i64),
    /// the profile does not have it: carried over with a new id
    CarriedOver(i64),
}

/// A message of the previous history and what becomes of it.
struct Fated {
    old_id: i64,
    fate: Fate,
    mark: Option<Mark>,
    token: i64,
}

/// The period of the profile (FR-024) and of each community (FR-033): a message before it was not
/// deleted, the profile just does not reach so far back. Time 0 does not count.
struct Period {
    start: Option<i64>,
    communities: HashMap<i64, i64>,
}

impl Period {
    fn of(mine: &[Msg], new: &Side) -> Period {
        let start = mine.iter().filter(|m| m.ts > 0).map(|m| m.ts).min();
        let mut communities: HashMap<i64, i64> = HashMap::new();
        for m in mine.iter().filter(|m| m.ts > 0 && m.code != Some(PIN) && new.communities.contains(&m.chat)) {
            let e = communities.entry(m.chat).or_insert(m.ts);
            *e = (*e).min(m.ts);
        }
        Period { start, communities }
    }

    fn contains(&self, chat: i64, ts: i64) -> bool {
        self.start.is_some_and(|s| ts >= s) && self.communities.get(&chat).is_none_or(|&first| ts >= first)
    }
}

/// What decides the fate of the messages of the previous history.
struct Judge {
    /// the messages of the profile by their key: (EventID, code)
    in_profile: HashMap<Key, (i64, Option<i64>)>,
    period: Period,
    /// the marks of the previous history by EventID
    marks: HashMap<i64, Mark>,
    /// messages of the previous history no profile had (translated from another one)
    unseen: HashSet<i64>,
    now_ms: i64,
}

impl Judge {
    fn new(con: &Connection, mine: &[Msg], new: &Side, now_ms: i64) -> Result<Judge> {
        let marks: HashMap<i64, Mark> = if has_table(con, "old", "ViberdbDeleted")? {
            let mut st = con.prepare("select EventID, Noticed, DeletedFor from old.ViberdbDeleted")?;
            st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?
        } else {
            HashMap::new()
        };
        let unseen: HashSet<i64> = if has_table(con, "old", "ViberdbOrigin")? {
            ids(con, "select EventID from old.ViberdbOrigin where Profile = 0")?
        } else {
            HashSet::new()
        };
        Ok(Judge {
            in_profile: mine.iter().map(|m| (m.key(m.chat), (m.id, m.code))).collect(),
            period: Period::of(mine, new),
            marks,
            unseen,
            now_ms,
        })
    }

    /// The fate of the message `m` of the previous history, `chat` its chat in the new numbering; a message
    /// carried over takes its id from `event_ids`.
    fn fate(&self, m: &Msg, chat: i64, event_ids: &mut Ids) -> Fated {
        let mark = self.marks.get(&m.id).cloned();
        let fate = match self.in_profile.get(&m.key(chat)) {
            Some(&(id, code)) if code == Some(DELETED_FOR_EVERYONE) && m.code != Some(DELETED_FOR_EVERYONE) => {
                let mark = mark.filter(|(_, f)| f == "everyone").unwrap_or((self.now_ms, "everyone".into()));
                return Fated { old_id: m.id, fate: Fate::Replaced(id), mark: Some(mark), token: m.token };
            }
            Some(_) => Fate::Kept,
            None => Fate::CarriedOver(event_ids.take(m.id)),
        };
        let mark = match fate {
            Fate::Kept => None,
            _ if mark.is_some() => mark,
            _ => {
                let seen = !self.unseen.contains(&m.id);
                (self.period.contains(chat, m.ts) && seen && m.code != Some(DELETED_FOR_EVERYONE))
                    .then(|| (self.now_ms, "me".to_string()))
            }
        };
        Fated { old_id: m.id, fate, mark, token: m.token }
    }
}

/// The rows of the previous history that go into the new one: old id -> new id.
#[derive(Default)]
struct Picked {
    events: BTreeMap<i64, i64>,
    reactions: BTreeMap<i64, i64>,
    /// messages of the profile whose row the previous content replaces
    replaced: Vec<i64>,
}

/// The messages carried over or replaced and the reactions of the messages carried over (FR-032: they
/// stay with them; the others are the profile's).
fn pick(con: &Connection, lay: Layout, fates: &[Fated], event_ids: &mut Ids) -> Result<Picked> {
    let carried: HashSet<i64> =
        fates.iter().filter(|f| matches!(f.fate, Fate::CarriedOver(_)) && f.token != 0).map(|f| f.token).collect();
    let mut picked = Picked::default();
    if lay == Layout::Split {
        picked.events = pick_likes(con, &carried, event_ids)?;
    } else {
        picked.reactions = pick_reactions(con, &carried)?;
    }
    for f in fates {
        match f.fate {
            Fate::CarriedOver(to) => {
                picked.events.insert(f.old_id, to);
            }
            Fate::Replaced(to) => {
                picked.events.insert(f.old_id, to);
                picked.replaced.push(to);
            }
            Fate::Kept => {}
        }
    }
    Ok(picked)
}

/// 27.x: the like events of the previous history on the messages carried over (`carried`: their tokens).
fn pick_likes(con: &Connection, carried: &HashSet<i64>, event_ids: &mut Ids) -> Result<BTreeMap<i64, i64>> {
    let mut st = con.prepare(
        "select e.EventID, m.Body from old.Events e left join old.Messages m on m.EventID = e.EventID \
         where e.Type = 3",
    )?;
    let likes: Vec<(i64, String)> =
        st.query_map([], |r| Ok((r.get(0)?, sqlite::text(r.get_ref(1)?))))?.collect::<rusqlite::Result<_>>()?;
    let mut picked = BTreeMap::new();
    for (id, target) in likes {
        if target.trim().parse::<i64>().is_ok_and(|t| carried.contains(&t)) {
            picked.insert(id, event_ids.take(id));
        }
    }
    Ok(picked)
}

/// 29.x: the reactions of the previous history on the messages carried over (`carried`: their tokens).
fn pick_reactions(con: &Connection, carried: &HashSet<i64>) -> Result<BTreeMap<i64, i64>> {
    let mut picked = BTreeMap::new();
    if !has_table(con, "old", "Reactions")? || !has_table(con, "main", "Reactions")? {
        return Ok(picked);
    }
    let mut reaction_ids = Ids::new(ids(con, "select ReactionID from main.Reactions")?);
    let mut st = con.prepare("select ReactionID, MessageToken from old.Reactions")?;
    let rows: Vec<(i64, i64)> = st
        .query_map([], |r| Ok((r.get(0)?, sqlite::json(r.get_ref(1)?).as_i64().unwrap_or(0))))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, target) in rows {
        if carried.contains(&target) {
            picked.insert(id, reaction_ids.take(id));
        }
    }
    Ok(picked)
}

/// The maps of ids as temporary tables (dropped by `drop_maps`), the rows the previous content replaces
/// deleted, then the rows of every table carried over.
fn copy_rows(con: &Connection, lay: Layout, map: &Mapping, picked: &Picked) -> Result<()> {
    temp_map(con, "vdb_contacts", &map.contacts)?;
    temp_map(con, "vdb_chats", &map.chats)?;
    temp_map(con, "vdb_kept_contacts", &map.kept_contacts)?;
    temp_map(con, "vdb_kept_chats", &map.kept_chats)?;
    temp_map(con, "vdb_events", &picked.events)?;
    temp_map(con, "vdb_reactions", &picked.reactions)?;
    for id in &picked.replaced {
        con.execute("delete from main.Events where EventID = ?1", [id])?;
        if lay == Layout::Split {
            con.execute("delete from main.Messages where EventID = ?1", [id])?;
        }
    }
    let people: &[(&str, &str)] = &[("ContactID", "vdb_contacts")];
    let both: &[(&str, &str)] = &[("ChatID", "vdb_chats"), ("ContactID", "vdb_contacts")];
    let kept = |table, key, pick, remap| Carry { table, key, pick, remap, ignore: false };
    carry(con, &kept("Contact", "ContactID", "vdb_kept_contacts", &[]))?;
    carry(con, &kept("ChatInfo", "ChatID", "vdb_kept_chats", &[]))?;
    carry(con, &kept("ChatRelation", "ChatID", "vdb_kept_chats", people))?;
    carry(con, &kept("Events", "EventID", "vdb_events", both))?;
    if lay == Layout::Split {
        carry(con, &kept("Messages", "EventID", "vdb_events", &[]))?;
    } else {
        carry(con, &Carry { ignore: true, ..kept("Reactions", "ReactionID", "vdb_reactions", both) })?;
    }
    Ok(())
}

/// The marks of the messages carried over or replaced, the origin of the rows carried over and the journal
/// of members of the previous history, in the new numbering.
fn carry_viberdb_tables(con: &Connection, fates: &[Fated], picked: &Picked) -> Result<()> {
    let mut st = con.prepare("insert or replace into main.ViberdbDeleted values (?1, ?2, ?3, ?4)")?;
    for f in fates {
        if let (Some((noticed, scope)), Some(to)) = (&f.mark, picked.events.get(&f.old_id)) {
            st.execute(rusqlite::params![to, f.token, noticed, scope])?;
        }
    }
    if has_table(con, "old", "ViberdbOrigin")? {
        con.execute_batch(
            "insert or replace into main.ViberdbOrigin (EventID, Token, Schema, Profile)
             select p.new, o.Token, o.Schema, o.Profile from old.ViberdbOrigin o join temp.vdb_events p on p.old = o.EventID",
        )?;
    }
    if has_table(con, "old", "ViberdbMembers")? {
        con.execute_batch(
            "insert into main.ViberdbMembers (ChatID, ContactID, Change, Noticed)
             select coalesce((select new from temp.vdb_chats where old = o.ChatID), o.ChatID),
                    coalesce((select new from temp.vdb_contacts where old = o.ContactID), o.ContactID),
                    o.Change, o.Noticed
               from old.ViberdbMembers o order by o.rowid",
        )?;
    }
    Ok(())
}

fn drop_maps(con: &Connection) -> Result<()> {
    con.execute_batch(
        "drop table temp.vdb_contacts; drop table temp.vdb_chats; drop table temp.vdb_kept_contacts;
         drop table temp.vdb_kept_chats; drop table temp.vdb_events; drop table temp.vdb_reactions;",
    )?;
    Ok(())
}

/// Merges the previous history (attached as `old`) into the new one (main, the profile): research R4 - R6.
/// Returns the messages of the profile the previous history did not have.
fn merge(con: &Connection, phone: &str, now_ms: i64) -> Result<i64> {
    let lay = layout(con, "main")?;
    if layout(con, "old")? != lay {
        return crate::base::error::fail(
            "the previous history has another layout of the tables; it is not carried over",
        );
    }
    let new = load_side(con, "main", phone)?;
    let old = load_side(con, "old", phone)?;
    let map = map_sides(&old, &new);
    let mine = load_messages(con, lay, "main")?;
    let theirs = load_messages(con, lay, "old")?;
    let before: HashSet<Key> = theirs.iter().map(|m| m.key(map.chat(m.chat))).collect();
    let new_messages = count_of(mine.iter().filter(|m| !before.contains(&m.key(m.chat))).count());

    let judge = Judge::new(con, &mine, &new, now_ms)?;
    let mut event_ids = Ids::new(ids(con, "select EventID from main.Events")?);
    let fates: Vec<Fated> = theirs.iter().map(|m| judge.fate(m, map.chat(m.chat), &mut event_ids)).collect();
    let picked = pick(con, lay, &fates, &mut event_ids)?;
    copy_rows(con, lay, &map, &picked)?;
    carry_viberdb_tables(con, &fates, &picked)?;
    record_member_changes(con, &old, &new, &map, now_ms)?;
    drop_maps(con)?;
    Ok(new_messages)
}

/// The journal of members (FR-029, research R6): for every chat of the profile that the previous history
/// had too, who joined and who left since.
fn record_member_changes(con: &Connection, old: &Side, new: &Side, map: &Mapping, now_ms: i64) -> Result<()> {
    let mut st =
        con.prepare("insert into main.ViberdbMembers (ChatID, ContactID, Change, Noticed) values (?1, ?2, ?3, ?4)")?;
    for (old_chat, to) in &map.chats {
        if map.kept_chats.contains_key(old_chat) || !new.chats.contains_key(to) {
            continue;
        }
        let was: BTreeSet<i64> = old
            .members
            .get(old_chat)
            .map(|m| m.iter().map(|c| map.contacts.get(c).copied().unwrap_or(*c)).collect())
            .unwrap_or_default();
        let empty = BTreeSet::new();
        let is = new.members.get(to).unwrap_or(&empty);
        for c in is.difference(&was) {
            st.execute(rusqlite::params![to, c, "joined", now_ms])?;
        }
        for c in was.difference(is) {
            st.execute(rusqlite::params![to, c, "left", now_ms])?;
        }
    }
    Ok(())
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
pub fn build(work: &Path, old: Option<&Path>, phone: &str, now_ms: i64) -> Result<Built> {
    let con = Connection::open(work)?;
    // as Viber: no foreign keys (the bundled SQLite turns them on); rows are carried over in any order,
    // and a cascade must not delete anything
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    drop_triggers(&con)?;
    con.execute_batch(TABLES)?;
    let mut new_messages = count_of(load_messages(&con, layout(&con, "main")?, "main")?.len());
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
            crate::viber::migrate::to_83(&c)?;
            mark_translated(&c, history)?;
        }
        con.execute("attach database ?1 as old", [source.to_string_lossy()])?;
        con.execute_batch("begin")?;
        let merged = merge(&con, phone, now_ms).and_then(|n| {
            if let Meeting::ProfileUp = how {
                keep_indexes(&con)?;
            }
            if profile.and_then(family) == history.and_then(family) && profile < history {
                // the same tables, an older schema: the history keeps the newer one
                con.execute_batch(
                    "insert into main.Versions select * from old.Versions
                      where VersionNumber not in (select VersionNumber from main.Versions)",
                )?;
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
    let layout = layout(&con, "main")?;
    Ok(Built {
        messages: count_of(load_messages(&con, layout, "main")?.len()),
        new_messages,
        deleted: count(&con, "select count(*) from ViberdbDeleted")?,
        schema: schema_version(&con, "main"),
        viber_version: viber_version(&con, "main"),
    })
}

/// The indexes of the previous history on the tables a translation made anew (a profile older than the
/// copy); one that cannot be made is left out.
fn keep_indexes(con: &Connection) -> Result<()> {
    let sql: Vec<String> = {
        let mut st = con.prepare(
            "select sql from old.sqlite_master where type = 'index' and sql is not null \
             and tbl_name in ('Events', 'Reactions')",
        )?;
        st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
    };
    for s in sql {
        let _ = con.execute_batch(&s);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::json::field;
    use crate::history::{Data, Query};
    use serde_json::{Map, Value};

    const T0: i64 = 1_765_000_000_000;
    const MIN: i64 = 60_000;
    const NOW: i64 = 1_766_000_000_000;

    /// A message: id, minute, direction, chat, contact, token, code, body.
    type Row = (i64, i64, i64, i64, i64, i64, i64, &'static str);

    /// A history: contacts (id, name, number, mid), chats (id, name, token, flags, PGType), members,
    /// messages (id, minute, direction, chat, contact, token, code, body), reactions (id, minute, chat,
    /// contact, token, liked token).
    #[derive(Clone, Default)]
    struct Hist {
        contacts: Vec<(i64, &'static str, &'static str, &'static str)>,
        chats: Vec<(i64, &'static str, i64, i64, i64)>,
        members: Vec<(i64, i64)>,
        messages: Vec<Row>,
        reactions: Vec<(i64, i64, i64, i64, i64, i64)>,
    }

    #[allow(clippy::too_many_lines, reason = "one scenario checked step by step")]
    fn make(path: &Path, split: bool, h: &Hist) {
        let con = Connection::open(path).unwrap();
        con.execute_batch(
            "create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT);
             create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
             create table ChatRelation(ChatID INTEGER, ContactID INTEGER);
             create table Versions(VersionNumber TEXT, TimeStamp INT);
             create table Settings(Title TEXT, Value TEXT);",
        )
        .unwrap();
        if split {
            con.execute_batch(
                "insert into Versions values ('69.0.0.0', 1);
                 create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT, Type INT,
                                     ChatID INT, ContactID INT, Token INT);
                 create table Messages(EventID INTEGER PRIMARY KEY, Type INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                                       ThumbnailPath TEXT);
                 create trigger remove_event after delete on Events begin
                     delete from Messages where EventID = old.EventID; end;",
            )
            .unwrap();
        } else {
            con.execute_batch(
                "insert into Versions values ('83.0.0.0', 1);
                 create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT, ChatID INT,
                                     ContactID INT, Token INT, MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                                     ThumbnailPath TEXT);
                 create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, ChatID INT,
                                        ContactID INT, Token INT, MessageToken INT, ReactionType TEXT,
                                        UNIQUE (ChatID, MessageToken, ContactID));",
            )
            .unwrap();
        }
        for (id, name, number, mid) in &h.contacts {
            con.execute("insert into Contact values (?1, ?2, '', ?3, ?4)", rusqlite::params![id, name, number, mid])
                .unwrap();
        }
        for (id, name, token, flags, pg) in &h.chats {
            let token = (*token != 0).then_some(*token);
            con.execute(
                "insert into ChatInfo values (?1, ?2, ?3, ?4, ?5)",
                rusqlite::params![id, name, token, flags, pg],
            )
            .unwrap();
        }
        for (chat, contact) in &h.members {
            con.execute("insert into ChatRelation values (?1, ?2)", [chat, contact]).unwrap();
        }
        for (id, min, dir, chat, contact, token, code, body) in &h.messages {
            let ts = T0 + min * MIN;
            let body = (code != &DELETED_FOR_EVERYONE).then_some(*body);
            if split {
                con.execute(
                    "insert into Events values (?1, ?2, ?3, 0, ?4, ?5, ?6)",
                    rusqlite::params![id, ts, dir, chat, contact, token],
                )
                .unwrap();
                con.execute(
                    "insert into Messages values (?1, ?2, ?3, null, '', '')",
                    rusqlite::params![id, code, body],
                )
                .unwrap();
            } else {
                con.execute(
                    "insert into Events values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, null, '', '')",
                    rusqlite::params![id, ts, dir, chat, contact, token, code, body],
                )
                .unwrap();
            }
        }
        for (id, min, chat, contact, token, liked) in &h.reactions {
            let ts = T0 + min * MIN;
            if split {
                con.execute(
                    "insert into Events values (?1, ?2, 0, 3, ?3, ?4, ?5)",
                    rusqlite::params![id, ts, chat, contact, token],
                )
                .unwrap();
                con.execute(
                    "insert into Messages values (?1, null, ?2, null, '', '')",
                    rusqlite::params![id, liked.to_string()],
                )
                .unwrap();
            } else {
                con.execute(
                    "insert into Reactions values (?1, ?2, ?3, ?4, ?5, ?6, '1')",
                    rusqlite::params![id, ts, chat, contact, token, liked],
                )
                .unwrap();
            }
        }
    }

    /// The owner (1) and Alice (2) in a direct chat (10), Bob (3) with them in a group (20), a community
    /// (30) with a pin and four posts.
    fn first() -> Hist {
        Hist {
            contacts: vec![
                (1, "Me", "+375000000001", "mid-me"),
                (2, "Alice", "+375000000002", "mid-alice"),
                (3, "Bob", "+375000000003", "mid-bob"),
                (4, "Carol", "+375000000004", "mid-carol"),
            ],
            chats: vec![(10, "", 0, 0, 255), (20, "Family", 7001, 4, 255), (30, "News", 7002, 4, COMMUNITY)],
            members: vec![(10, 1), (10, 2), (20, 1), (20, 2), (20, 3), (30, 1)],
            messages: vec![
                (1, 0, 0, 10, 2, 101, 1, "hi"),
                (2, 1, 1, 10, 1, 102, 1, "hello"),
                (3, 2, 0, 10, 2, 103, 1, "secret"),
                (4, 3, 0, 20, 3, 104, 1, "family news"),
                (5, 1, 0, 30, 4, 105, PIN, "pinned"),
                (6, 2, 0, 30, 4, 106, 1, "post 1"),
                (7, 3, 0, 30, 4, 107, 1, "post 2"),
                (8, 4, 0, 30, 4, 108, 1, "post 3"),
                (9, 5, 0, 30, 4, 109, 1, "post 4"),
            ],
            reactions: vec![(51, 6, 10, 2, 201, 102), (52, 7, 20, 2, 202, 104)],
        }
    }

    struct Run {
        _dir: tempfile::TempDir,
        history: PathBuf,
        built: Built,
    }

    use std::path::PathBuf;

    /// Builds the history of `profile` with `previous` (a history built the same way) carried over.
    fn run(split: bool, previous: Option<&Path>, profile: &Hist) -> Run {
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path().join("history.db");
        make(&history, split, profile);
        let built = build(&history, previous, "375000000001", NOW).unwrap();
        Run { _dir: dir, history, built }
    }

    fn records(path: &Path, chat: i64, reactions: bool) -> Vec<Map<String, Value>> {
        let data = Data::open(path, Some("375000000001")).unwrap();
        let mut out = Vec::new();
        data.messages(&Query { chat_ids: Some(&[chat]), reactions, ..Default::default() }, |m| {
            out.push(m.json());
            Ok(())
        })
        .unwrap();
        out
    }

    /// (text, deleted_for) of the messages of a chat.
    fn texts(path: &Path, chat: i64) -> Vec<(String, String)> {
        records(path, chat, false)
            .iter()
            .map(|m| (field(m, "text").to_string(), field(m, "deleted_for").to_string()))
            .collect()
    }

    fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
        v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    fn both(check: impl Fn(bool, &str)) {
        for (split, name) in [(true, "27.x"), (false, "29.x")] {
            check(split, name);
        }
    }

    #[test]
    fn the_first_history_is_the_profile() {
        both(|split, name| {
            let r = run(split, None, &first());
            assert_eq!((r.built.messages, r.built.new_messages, r.built.deleted), (9, 9, 0), "{name}");
            let con = Connection::open(&r.history).unwrap();
            assert_eq!(count(&con, "select count(*) from sqlite_master where type = 'trigger'").unwrap(), 0, "{name}");
            assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 0, "{name}: nothing noticed yet");
        });
    }

    #[test]
    fn deleted_messages_stay_with_a_mark() {
        both(|split, name| {
            let one = run(split, None, &first());
            let mut later = first();
            // 103 deleted for me (gone), 102 deleted for everyone (code 72, text cleared), a new message
            later.messages.retain(|m| m.5 != 103);
            later.messages[1] = (2, 1, 1, 10, 1, 102, DELETED_FOR_EVERYONE, "");
            later.messages.push((10, 8, 0, 10, 2, 110, 1, "new"));
            let two = run(split, Some(&one.history), &later);
            assert_eq!((two.built.messages, two.built.new_messages, two.built.deleted), (10, 1, 2), "{name}");
            assert_eq!(
                texts(&two.history, 10),
                pairs(&[("hi", ""), ("hello", "everyone"), ("secret", "me"), ("new", "")]),
                "{name}"
            );
            let m = &records(&two.history, 10, false)[2];
            assert_eq!(m["deleted_in_viber"], serde_json::json!(crate::history::ts_local(&NOW.into())), "{name}");
            assert_eq!(field(&records(&two.history, 10, false)[0], "sender"), "Alice", "{name}");

            // the next run keeps the marks as they were; a message back in the profile loses its mark
            let mut back = later.clone();
            back.messages.push((3, 2, 0, 10, 2, 103, 1, "secret"));
            let dir = tempfile::tempdir().unwrap();
            let history = dir.path().join("h.db");
            make(&history, split, &back);
            build(&history, Some(&two.history), "375000000001", NOW + 1000).unwrap();
            assert_eq!(
                texts(&history, 10),
                pairs(&[("hi", ""), ("hello", "everyone"), ("secret", ""), ("new", "")]),
                "{name}"
            );
            let con = Connection::open(&history).unwrap();
            assert_eq!(
                count(&con, "select Noticed from ViberdbDeleted").unwrap(),
                NOW,
                "{name}: the first time it was noticed"
            );
        });
    }

    #[test]
    fn a_profile_restored_in_part_keeps_the_older_history_unmarked() {
        both(|split, name| {
            let one = run(split, None, &first());
            // a new installation: other ids for everybody, only the messages from minute 2 on came back
            let fresh = Hist {
                contacts: vec![(1, "Me", "+375000000001", "mid-me"), (7, "Alice", "+375000000002", "mid-alice")],
                chats: vec![(5, "", 0, 0, 255)],
                members: vec![(5, 1), (5, 7)],
                messages: vec![(1, 2, 0, 5, 7, 103, 1, "secret"), (2, 9, 0, 5, 7, 111, 1, "after")],
                reactions: vec![],
            };
            let two = run(split, Some(&one.history), &fresh);
            assert_eq!(
                texts(&two.history, 5),
                pairs(&[("hi", ""), ("hello", ""), ("secret", ""), ("after", "")]),
                "{name}"
            );
            let senders: Vec<String> =
                records(&two.history, 5, false).iter().map(|m| field(m, "sender").to_string()).collect();
            assert_eq!(senders, ["Alice", "me", "Alice", "Alice"], "{name}");
            // within the period of the profile the chats that did not come back count as deleted (FR-024)
            assert_eq!(two.built.deleted, 5, "{name}");
            // the chats the profile lost stay, with their members and messages
            let data = Data::open(&two.history, Some("375000000001")).unwrap();
            let family = data.resolve_chat("Family").unwrap();
            assert_eq!((family.members, family.messages), (3, 1), "{name}");
            assert!(family.id < 0 || family.id == 20, "{name}: {}", family.id);
        });
    }

    #[test]
    fn the_cleanup_of_a_community_is_not_a_deletion() {
        both(|split, name| {
            let one = run(split, None, &first());
            let mut later = first();
            // Viber kept the pin and the last posts: post 1 went with the cleanup, post 3 was deleted
            later.messages.retain(|m| ![106, 108].contains(&m.5));
            later.contacts.retain(|c| c.0 != 4);
            let two = run(split, Some(&one.history), &later);
            assert_eq!(
                texts(&two.history, 30),
                pairs(&[("pinned", ""), ("post 1", ""), ("post 2", ""), ("post 3", "me"), ("post 4", "")]),
                "{name}"
            );
            let data = Data::open(&two.history, Some("375000000001")).unwrap();
            assert!(data.contact(4).is_some_and(|c| c.name == "Carol"), "{name}: the contact stays");
        });
    }

    #[test]
    fn a_profile_without_messages_marks_nothing() {
        both(|split, name| {
            let one = run(split, None, &first());
            let empty = Hist { messages: vec![], reactions: vec![], ..first() };
            let two = run(split, Some(&one.history), &empty);
            assert_eq!((two.built.messages, two.built.deleted), (9, 0), "{name}");
        });
    }

    #[test]
    fn reactions_follow_the_profile_except_on_messages_it_lost() {
        both(|split, name| {
            let one = run(split, None, &first());
            let mut later = first();
            later.reactions.clear(); // both taken back...
            later.messages.retain(|m| m.5 != 102); // ...and the message of the first deleted
            let two = run(split, Some(&one.history), &later);
            let liked: Vec<String> = records(&two.history, 10, true)
                .iter()
                .filter(|m| field(m, "type") == "reaction")
                .map(|m| field(m, "text").to_string())
                .collect();
            assert_eq!(liked, ["reaction to message 102"], "{name}");
            assert!(records(&two.history, 20, true).iter().all(|m| field(m, "type") != "reaction"), "{name}");
        });
    }

    #[test]
    fn the_journal_of_members() {
        both(|split, name| {
            let one = run(split, None, &first());
            let mut later = first();
            later.members.retain(|m| *m != (20, 3));
            later.members.push((20, 4));
            later.contacts.retain(|c| c.0 != 3);
            let two = run(split, Some(&one.history), &later);
            let con = Connection::open(&two.history).unwrap();
            let mut st =
                con.prepare("select ChatID, ContactID, Change, Noticed from ViberdbMembers order by Change").unwrap();
            let rows: Vec<(i64, i64, String, i64)> = st
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .map(|x| x.unwrap())
                .collect();
            assert_eq!(rows, [(20, 4, "joined".into(), NOW), (20, 3, "left".into(), NOW)], "{name}");
            let data = Data::open(&two.history, Some("375000000001")).unwrap();
            assert!(data.contact(3).is_some_and(|c| c.name == "Bob"), "{name}: who left stays");
            assert_eq!(data.resolve_chat("Family").unwrap().members, 3, "{name}: the members are the profile's");
            // the journal is carried over
            let three = run(split, Some(&two.history), &later);
            let con = Connection::open(&three.history).unwrap();
            assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 2, "{name}");
        });
    }

    #[test]
    fn a_profile_older_than_the_copy_is_translated_up() {
        // the copy is in 83; the profile came back in 69 (an older Viber): the history stays in 83
        let one = run(false, None, &first());
        let mut older = first();
        older.messages.retain(|m| m.5 != 103);
        older.reactions.clear();
        let two = run(true, Some(&one.history), &older);
        assert_eq!((two.built.schema, two.built.messages, two.built.deleted), (Some(83), 9, 1));
        assert_eq!(texts(&two.history, 10), pairs(&[("hi", ""), ("hello", ""), ("secret", "me")]));
        let con = Connection::open(&two.history).unwrap();
        assert_eq!(count(&con, "select count(*) from ViberdbOrigin where Schema = 69").unwrap(), 8, "translated");
        assert_eq!(count(&con, "select count(*) from sqlite_master where name = 'Messages'").unwrap(), 0);
    }

    #[test]
    fn schemas_of_the_same_tables_keep_the_newer() {
        let one = run(false, None, &first());
        Connection::open(&one.history).unwrap().execute_batch("insert into Versions values ('85.0.0.0', 2)").unwrap();
        let two = run(false, Some(&one.history), &first());
        assert_eq!(two.built.schema, Some(85), "83 after 85: the history stays in 85");
        assert!(meeting(Some(90), Some(83)).is_err());
        assert!(meeting(None, Some(83)).is_err());
        assert!(matches!(meeting(None, None), Ok(Meeting::Same)));
    }

    #[test]
    fn the_same_profile_again_gives_the_same_history() {
        both(|split, name| {
            let one = run(split, None, &first());
            // a new installation: ids taken, chats and contacts lost, a message deleted for everyone
            let fresh = Hist {
                contacts: vec![(1, "Me", "+375000000001", "mid-me"), (2, "Dan", "+375000000009", "mid-dan")],
                chats: vec![(10, "", 0, 0, 255)],
                members: vec![(10, 1), (10, 2)],
                messages: vec![(1, 2, 0, 10, 2, 900, 1, "other"), (3, 3, 0, 10, 2, 901, DELETED_FOR_EVERYONE, "")],
                reactions: vec![],
            };
            let two = run(split, Some(&one.history), &fresh);
            let three = run(split, Some(&two.history), &fresh);
            assert_eq!((two.built.new_messages, three.built.new_messages), (2, 0), "{name}");
            assert_eq!(Built { new_messages: 0, ..two.built.clone() }, three.built, "{name}");
            let rows = |p: &Path| {
                crate::sample::dump(p)
                    .into_iter()
                    .filter(|r| !r.starts_with("Versions") && !r.starts_with("sqlite_"))
                    .collect::<Vec<_>>()
            };
            assert_eq!(rows(&two.history), rows(&three.history), "{name}");
            let data = Data::open(&three.history, Some("375000000001")).unwrap();
            assert_eq!(data.resolve_chat("Family").unwrap().messages, 1, "{name}");
            assert_eq!(records(&three.history, 10, false).len(), 2, "{name}: Dan's chat is not Alice's");
        });
    }

    #[test]
    fn ids_taken_in_the_profile_become_negative_and_stay() {
        let mut ids = Ids::new([1, 2, 3].into_iter().collect());
        assert_eq!((ids.take(7), ids.take(2), ids.take(3), ids.take(-1)), (7, -1, -2, -3));
    }
}
