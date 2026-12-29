//! A file for Viber (spec 023): the database of the profile, whose rows stay as they are, with what only the
//! history of the copy has. Unlike the merge of a copy, the result is a database of Viber: its triggers, no
//! tables of viberdb, ids above the counters of Viber. It is built in memory; the caller writes it.

mod guard;
mod pairs;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use rusqlite::{Connection, MAIN_DB};

use self::guard::Guard;
pub use self::pairs::{Pair, Proof};
use super::carry::{carry, drop_maps, picks, temp_maps};
use super::merge::{Mark, Picked, by_tokens, pick_likes, pick_reactions};
use super::messages::{Msg, Tokens, load_messages};
use super::sides::{Mapping, Side, load_side, map_sides_with};
use super::{Ids, TABLES, count_of, drop_triggers, has_table, ids, mark_translated};
use crate::base::error::{Result, fail};
use crate::base::sqlite;
use crate::viber::merge::{self as merge_sql, Id};
use crate::viber::restore as sql;
use crate::viber::schema::{Generation, family, version as schema_version};

/// What to take from the copy.
#[derive(Default)]
pub struct Wanted {
    /// the messages the owner deleted in Viber too
    pub deleted: bool,
    /// join the two chats of one person
    pub join: bool,
    /// only these chats of the copy
    pub chats: Option<HashSet<i64>>,
    /// epoch ms
    pub since: Option<i64>,
    pub until: Option<i64>,
}

impl Wanted {
    fn all(&self) -> bool {
        self.chats.is_none() && self.since.is_none() && self.until.is_none()
    }

    fn takes(&self, m: &Msg) -> bool {
        self.chats.as_ref().is_none_or(|c| c.contains(&m.chat))
            && self.since.is_none_or(|t| m.ts >= t)
            && self.until.is_none_or(|t| m.ts < t)
    }
}

/// What was added and what was left out.
#[derive(Debug, Default)]
pub struct Restored {
    pub messages: i64,
    pub reactions: i64,
    pub chats: i64,
    pub contacts: i64,
    /// left out: the messages the owner deleted, those deleted for everyone, posts of communities the profile has
    pub deleted: i64,
    pub deleted_everyone: i64,
    pub posts: i64,
    /// added messages Viber will show as unread
    pub unread: i64,
    /// the paths of the files of the messages added
    pub files: Vec<String>,
    pub pairs: Vec<Pair>,
}

/// Fills `con`, the database of the profile of the account `phone` in memory, with what only the history at `copy`
/// has. On an error `con` is of no use.
pub fn restore(con: &mut Connection, copy: &Path, phone: &str, wanted: &Wanted) -> Result<Restored> {
    attach_copy(con, copy)?;
    con.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA temp_store = MEMORY")?;
    let triggers: Vec<String> = strings(con, sql::TRIGGERS)?;
    drop_triggers(con)?;
    let guard = Guard::of(con)?;
    con.execute_batch("begin")?;
    let layout = Generation::of(con, "main")?;
    let (new, old) = (load_side(con, "main", phone)?, load_side(con, "old", phone)?);
    let (mine, theirs) = (load_messages(con, layout, "main")?, load_messages(con, layout, "old")?);
    let mut out = add(con, layout, (&new, &old), (&mine, &theirs), wanted)?;
    guard.unchanged(con)?;
    out.unread = sql::read_marks(con)?;
    out.files = strings(con, sql::files(layout))?;
    guard.no_message_twice(con)?;
    drop_maps(con)?;
    out.pairs = pairs::settle(con, phone, &old, &theirs, wanted.join)?;
    con.execute_batch("commit; detach database old")?;
    for t in triggers {
        con.execute_batch(&t)?;
    }
    guard.sound(con)?;
    Ok(out)
}

/// The history of the copy as the database `old` of `con`, in memory, brought up to the tables of the profile.
fn attach_copy(con: &mut Connection, copy: &Path) -> Result<()> {
    let mut history = sqlite::open_ro(copy)?;
    let (profile, theirs) = (schema_version(con, "main"), schema_version(&history, "main"));
    let shown = |s: Option<i64>| s.map_or("unknown".to_string(), |s| s.to_string());
    let (Some(mine), Some(his)) = (profile.and_then(family), theirs.and_then(family)) else {
        return fail(format!(
            "the profile has database schema {} and the copy {}: viberdb cannot bring them together",
            shown(profile),
            shown(theirs)
        ));
    };
    if his > mine {
        return fail(format!(
            "the copy is of a newer Viber (database schema {}) than the profile ({}): update Viber first",
            shown(theirs),
            shown(profile)
        ));
    }
    if his < mine {
        let mut up = Connection::open_in_memory()?;
        put(&mut up, "main", &history.serialize(MAIN_DB)?)?;
        up.execute_batch(TABLES)?;
        merge_sql::link_likes(&up)?;
        crate::viber::migrate::to_83(&up)?;
        mark_translated(&up, theirs)?;
        history = up;
    }
    con.execute_batch("attach database ':memory:' as old")?;
    put(con, "old", &history.serialize(MAIN_DB)?)
}

/// The bytes of a database as the database `name` of `con`.
fn put(con: &mut Connection, name: &str, bytes: &[u8]) -> Result<()> {
    Ok(con.deserialize_read_exact(name, bytes, bytes.len(), false)?)
}

/// Adds the messages of the copy the profile lacks, with their chats, people and reactions.
fn add(
    con: &Connection,
    layout: Generation,
    (new, old): (&Side, &Side),
    (mine, theirs): (&[Msg], &[Msg]),
    wanted: &Wanted,
) -> Result<Restored> {
    let [contacts, chats, events, reactions] = sql::last_ids(con)?;
    let map = map_sides_with(old, new, &by_tokens(mine, theirs), (Ids::above(contacts), Ids::above(chats)));
    let mut out = Restored::default();
    let chosen = choose(&marks(con)?, (mine, theirs), (new, &map), wanted, &mut out);
    let mut event_ids = Ids::above(events);
    let tokens: HashSet<i64> = chosen.iter().map(|m| m.token).filter(|&t| t != 0).collect();
    let mut picked = Picked {
        events: chosen.iter().map(|m| (m.id, event_ids.take(m.id))).collect::<BTreeMap<i64, i64>>(),
        ..Picked::default()
    };
    if layout == Generation::V27 {
        let known = ids(con, sql::KNOWN_LIKES)?;
        let likes = pick_likes(con, &tokens, &known, &mut event_ids)?;
        out.reactions = count_of(likes.len());
        picked.events.extend(likes);
    } else {
        picked.reactions = pick_reactions(con, &tokens, &mut Ids::above(reactions))?;
    }
    temp_maps(con, &map, &picked)?;
    con.execute(sql::ONLY_CHATS_WITH_MESSAGES, [])?;
    if !wanted.all() {
        con.execute(&sql::only_people_named(layout), [])?;
    }
    for t in sql::tables(layout) {
        let n = count_of(carry(con, &t, picks(t.of))?);
        match (t.of, t.key == "ChatID" && t.refs.is_empty()) {
            (Id::Contact, _) => out.contacts = n,
            (Id::Chat, true) => out.chats = n,
            (Id::Reaction, _) => out.reactions = n,
            _ => {}
        }
    }
    for insert in merge_sql::carry_metadata(con, "temp.vdb_kept_chats", "temp.vdb_kept_contacts")? {
        con.execute(&insert, [])?;
    }
    sql::calm(con, layout)?;
    Ok(out)
}

/// The marks of the deletions in the copy by EventID.
fn marks(con: &Connection) -> Result<HashMap<i64, Mark>> {
    if !has_table(con, "old", "ViberdbDeleted")? {
        return Ok(HashMap::new());
    }
    let mut st = con.prepare("select EventID, Noticed, DeletedFor from old.ViberdbDeleted")?;
    Ok(st.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect::<rusqlite::Result<_>>()?)
}

/// The messages of the copy that are added, in the order of time; `out` gets the counts of those added and of
/// those the rules leave out.
fn choose<'a>(
    marks: &HashMap<i64, Mark>,
    (mine, theirs): (&[Msg], &'a [Msg]),
    (new, map): (&Side, &Mapping),
    wanted: &Wanted,
    out: &mut Restored,
) -> Vec<&'a Msg> {
    let mut seen: HashSet<_> = mine.iter().map(|m| m.key(m.chat)).collect();
    let known = Tokens::of(mine.iter().chain(theirs));
    // an edit goes with the message it changes: that of a message the profile has would not match its text
    let (messages, edits): (Vec<&Msg>, Vec<&Msg>) = theirs.iter().partition(|m| known.shows(m));
    let mut chosen = Vec::new();
    for m in messages {
        let chat = map.chat(m.chat);
        if !wanted.takes(m) || !seen.insert(m.key(chat)) {
            continue;
        }
        let deleted_for = marks.get(&m.id).map(|(_, scope)| scope.as_str());
        if deleted_for == Some("everyone") {
            out.deleted_everyone += 1;
        } else if deleted_for.is_some() && !wanted.deleted {
            out.deleted += 1;
        } else if new.communities.contains(&chat) {
            out.posts += 1;
        } else {
            chosen.push(m);
        }
    }
    out.messages = count_of(chosen.len());
    let added = Tokens::of(chosen.iter().copied());
    chosen.extend(edits.into_iter().filter(|m| !added.shows(m) && seen.insert(m.key(map.chat(m.chat)))));
    chosen.sort_by_key(|m| (m.ts, m.id));
    chosen
}

/// The first column of a query as text.
fn strings(con: &Connection, query: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(query)?;
    Ok(st.query_map([], |r| Ok(sqlite::text(r.get_ref(0)?)))?.collect::<rusqlite::Result<_>>()?)
}
