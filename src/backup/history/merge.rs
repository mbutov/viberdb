//! The merge of the previous history into the new one (research R4 - R6): which messages of the previous
//! history are kept, replaced or carried over, with their marks, and which of their reactions go along.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::Connection;

use super::carry::{carry_viberdb_tables, copy_rows, drop_maps};
use super::sides::{Side, load_side, map_sides, record_member_changes};
use super::{Ids, count_of, has_table, ids};
use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::codes::{DELETED_FOR_EVERYONE, PIN};
use crate::viber::merge as sql;
use crate::viber::schema::Generation;

/// A message as the history compares it.
#[derive(Clone, Debug)]
pub(super) struct Msg {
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

pub(super) fn load_messages(con: &Connection, layout: Generation, db: &str) -> Result<Vec<Msg>> {
    let mut st = con.prepare(&sql::messages(layout, db))?;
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

/// A mark "deleted in Viber": when it was noticed (ms) and for whom.
pub(super) type Mark = (i64, String);

/// What becomes of a message of the previous history.
pub(super) enum Fate {
    /// the profile has it: its row stays
    Kept,
    /// the profile has it deleted for everyone: the previous content goes into its row (id in the profile)
    Replaced(i64),
    /// the profile does not have it: carried over with a new id
    CarriedOver(i64),
}

/// A message of the previous history and what becomes of it.
pub(super) struct Fated {
    pub(super) old_id: i64,
    pub(super) fate: Fate,
    pub(super) mark: Option<Mark>,
    pub(super) token: i64,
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
pub(super) struct Picked {
    pub(super) events: BTreeMap<i64, i64>,
    pub(super) reactions: BTreeMap<i64, i64>,
    /// messages of the profile whose row the previous content replaces
    pub(super) replaced: Vec<i64>,
}

/// The messages carried over or replaced and the reactions of the messages carried over (FR-032: they
/// stay with them; the others are the profile's).
fn pick(con: &Connection, lay: Generation, fates: &[Fated], event_ids: &mut Ids) -> Result<Picked> {
    let carried: HashSet<i64> =
        fates.iter().filter(|f| matches!(f.fate, Fate::CarriedOver(_)) && f.token != 0).map(|f| f.token).collect();
    let mut picked = Picked::default();
    if lay == Generation::V27 {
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
    let mut st = con.prepare(sql::OLD_LIKES)?;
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
    if !sql::has_reactions(con, "old")? || !sql::has_reactions(con, "main")? {
        return Ok(picked);
    }
    let mut reaction_ids = Ids::new(ids(con, sql::REACTION_IDS)?);
    let mut st = con.prepare(sql::OLD_REACTIONS)?;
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

/// Merges the previous history (attached as `old`) into the new one (main, the profile): research R4 - R6.
/// Returns the messages of the profile the previous history did not have.
pub(super) fn merge(con: &Connection, phone: &str, now_ms: i64) -> Result<i64> {
    let lay = Generation::of(con, "main")?;
    if Generation::of(con, "old")? != lay {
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
    let mut event_ids = Ids::new(ids(con, sql::EVENT_IDS)?);
    let fates: Vec<Fated> = theirs.iter().map(|m| judge.fate(m, map.chat(m.chat), &mut event_ids)).collect();
    let picked = pick(con, lay, &fates, &mut event_ids)?;
    copy_rows(con, lay, &map, &picked)?;
    carry_viberdb_tables(con, &fates, &picked)?;
    record_member_changes(con, &old, &new, &map, now_ms)?;
    drop_maps(con)?;
    Ok(new_messages)
}
