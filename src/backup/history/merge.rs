//! The merge of the previous history into the new one (research R4 - R6): which messages of the previous
//! history are kept, replaced or carried over, with their marks, and which of their reactions go along.

use std::collections::{BTreeMap, HashMap, HashSet};

use rusqlite::Connection;

use super::carry::{carry_viberdb_tables, copy_rows, drop_maps, fill_sides};
use super::sides::{Side, load_side, map_sides, record_member_changes};
use super::{Ids, count_of, has_table, ids};
use crate::base::error::Result;
use crate::base::sqlite;
use crate::history::Period;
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

/// Old chat -> the one chat of the new history that has messages of it (by token): a chat the sides do not
/// name alike (one knows the person by the phone, the other by the Viber id) is found by its messages.
fn by_tokens(mine: &[Msg], theirs: &[Msg]) -> HashMap<i64, i64> {
    let at: HashMap<i64, i64> = mine.iter().filter(|m| m.token != 0).map(|m| (m.token, m.chat)).collect();
    let mut seen: HashMap<i64, HashSet<i64>> = HashMap::new();
    for m in theirs.iter().filter(|m| m.token != 0) {
        if let Some(&chat) = at.get(&m.token) {
            seen.entry(m.chat).or_default().insert(chat);
        }
    }
    seen.into_iter().filter(|(_, c)| c.len() == 1).filter_map(|(o, c)| c.into_iter().next().map(|n| (o, n))).collect()
}

pub(super) fn load_messages(con: &Connection, layout: Generation, db: &str) -> Result<Vec<Msg>> {
    let mut st = con.prepare(&sql::messages(con, layout, db)?)?;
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

/// Where the deletions of the owner leave the copy instead of staying marked (spec 020 FR-002): nowhere
/// (the default), in every chat, or in these chats of the profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Forget {
    #[default]
    Nothing,
    All,
    Chats(HashSet<i64>),
}

impl Forget {
    /// The policy for the manifest: a history built under another one still holds what the owner deleted. Empty when
    /// everything stays.
    pub fn describe(&self) -> String {
        match self {
            Forget::Nothing => String::new(),
            Forget::All => "none".into(),
            Forget::Chats(chats) => {
                let mut ids: Vec<i64> = chats.iter().copied().collect();
                ids.sort_unstable();
                ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
            }
        }
    }

    fn applies(&self, chat: i64) -> bool {
        match self {
            Forget::Nothing => false,
            Forget::All => true,
            Forget::Chats(chats) => chats.contains(&chat),
        }
    }
}

/// What becomes of a message of the previous history.
pub(super) enum Fate {
    /// the profile has it: its row stays
    Kept,
    /// the profile has it deleted for everyone: the previous content goes into its row (id in the profile)
    Replaced(i64),
    /// the profile does not have it: carried over with a new id
    CarriedOver(i64),
    /// the owner deleted it and the policy lets it go (spec 020): not carried, no mark
    Dropped,
    /// an added source has it deleted (marked, or deleted for everyone) and the history has its content:
    /// the row stays, with the mark of the source (004 FR-009); the id in the history
    KeptMarked(i64),
}

/// A message of the previous history and what becomes of it.
pub(super) struct Fated {
    pub(super) old_id: i64,
    pub(super) fate: Fate,
    pub(super) mark: Option<Mark>,
    pub(super) token: i64,
}

/// The period of the profile (FR-024) and of each community (FR-033); pins do not start a community.
fn period_of(mine: &[Msg], new: &Side) -> Period {
    let mut p = Period::default();
    for m in mine {
        p.see(m.ts);
        if m.code != Some(PIN) && new.communities.contains(&m.chat) {
            p.see_in(m.chat, m.ts);
        }
    }
    p
}

/// What the attached `old` history is: the previous history of the copy, or a source added with
/// `backup --add` (spec 004): a source never marks anything deleted, and what it brings was not seen in
/// the profile (FR-007, FR-023).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Previous,
    Source,
}

/// What decides the fate of the messages of the previous history.
struct Judge {
    /// the messages of the profile by their key: (EventID, code, time)
    in_profile: HashMap<Key, (i64, Option<i64>, i64)>,
    period: Period,
    /// the marks of the previous history by EventID
    marks: HashMap<i64, Mark>,
    /// messages of the previous history no profile had (translated from another one)
    unseen: HashSet<i64>,
    /// an added source: the messages of the history no profile showed (EventID), which a later edit of the
    /// source may change (004 FR-008)
    only_sources: HashSet<i64>,
    /// the time of the latest edit by token: of the history (`main`) and of the other side (`old`)
    edits: (HashMap<i64, i64>, HashMap<i64, i64>),
    now_ms: i64,
    mode: Mode,
    forget: Forget,
    /// chats of the history the filter of the copy skips (spec 021): their messages in the previous history
    /// are carried over as they were, never marked deleted for their absence from the profile
    skip: HashSet<i64>,
}

impl Judge {
    fn new(
        con: &Connection,
        mine: &[Msg],
        new: &Side,
        (now_ms, mode, forget): (i64, Mode, Forget),
        skip: HashSet<i64>,
    ) -> Result<Judge> {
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
        let (only_sources, edits) = if mode == Mode::Source {
            let only = if has_table(con, "main", "ViberdbOrigin")? {
                ids(con, "select EventID from main.ViberdbOrigin where Profile = 0")?
            } else {
                HashSet::new()
            };
            let lay = Generation::of(con, "main")?;
            (only, (edit_times(con, lay, "main")?, edit_times(con, lay, "old")?))
        } else {
            (HashSet::new(), (HashMap::new(), HashMap::new()))
        };
        Ok(Judge {
            in_profile: mine.iter().map(|m| (m.key(m.chat), (m.id, m.code, m.ts))).collect(),
            period: period_of(mine, new),
            marks,
            unseen,
            only_sources,
            edits,
            now_ms,
            mode,
            forget,
            skip,
        })
    }

    /// The owner deleted it (spec 020 FR-001): the row was lost (`me`), or it is the owner's own message
    /// deleted for everyone; someone else's message deleted for everyone is not the owner's deletion.
    fn own(m: &Msg, mark: &Mark) -> bool {
        mark.1 == "me" || (mark.1 == "everyone" && m.direction == 1)
    }

    /// The fate of the message `m` of the previous history, `chat` its chat in the new numbering; a message
    /// carried over takes its id from `event_ids`.
    fn fate(&self, m: &Msg, chat: i64, event_ids: &mut Ids) -> Fated {
        let mark = self.marks.get(&m.id).cloned();
        if self.mode == Mode::Previous && self.skip.contains(&chat) {
            // the profile side has none of its messages: the filter, not Viber, left them out
            let fate = match self.in_profile.get(&m.key(chat)) {
                Some(_) => Fate::Kept,
                None => Fate::CarriedOver(event_ids.take(m.id)),
            };
            return Fated { old_id: m.id, fate, mark, token: m.token };
        }
        let fate = match self.in_profile.get(&m.key(chat)) {
            Some(&(id, code, _)) if code == Some(DELETED_FOR_EVERYONE) && m.code != Some(DELETED_FOR_EVERYONE) => {
                let mark = mark.filter(|(_, f)| f == "everyone").unwrap_or((self.now_ms, "everyone".into()));
                // the owner's own message deleted for everyone: the profile row stays without the old text
                if self.mode == Mode::Previous && Self::own(m, &mark) && self.forget.applies(chat) {
                    return Fated { old_id: m.id, fate: Fate::Dropped, mark: None, token: m.token };
                }
                return Fated { old_id: m.id, fate: Fate::Replaced(id), mark: Some(mark), token: m.token };
            }
            // 004 FR-009: what a source has deleted keeps its content here, marked
            Some(&(id, code, _)) if self.mode == Mode::Source && code != Some(DELETED_FOR_EVERYONE) => {
                let deleted = (m.code == Some(DELETED_FOR_EVERYONE)).then(|| (self.now_ms, "everyone".to_string()));
                if let Some(mark) = mark.clone().or(deleted) {
                    return Fated { old_id: m.id, fate: Fate::KeptMarked(id), mark: Some(mark), token: m.token };
                }
                if self.later_edit(m, id) { Fate::Replaced(id) } else { Fate::Kept }
            }
            Some(_) => Fate::Kept,
            None => Fate::CarriedOver(event_ids.take(m.id)),
        };
        let mark = match fate {
            Fate::Kept | Fate::KeptMarked(_) | Fate::Dropped => None,
            _ if mark.is_some() => mark,
            // the absence from an added source means nothing (004 FR-007)
            _ if self.mode == Mode::Source => None,
            _ => {
                let seen = !self.unseen.contains(&m.id);
                (self.period.contains(chat, m.ts) && seen && m.code != Some(DELETED_FOR_EVERYONE))
                    .then(|| (self.now_ms, "me".to_string()))
            }
        };
        if let (Fate::CarriedOver(_), Some(mk)) = (&fate, &mark)
            && self.mode == Mode::Previous
            && Self::own(m, mk)
            && self.forget.applies(chat)
        {
            return Fated { old_id: m.id, fate: Fate::Dropped, mark: None, token: m.token };
        }
        Fated { old_id: m.id, fate, mark, token: m.token }
    }
}

impl Judge {
    /// 004 FR-008, research R2: the source has a later edit of a message the history got only from sources
    /// (`id` in the history): an edited version beats an unedited one, of two the later edit; on a tie the
    /// history stays. A message the history saw in the profile is never changed by a source.
    fn later_edit(&self, m: &Msg, id: i64) -> bool {
        if m.token == 0 || !self.only_sources.contains(&id) {
            return false;
        }
        let theirs = self.edits.1.get(&m.token).copied().unwrap_or(0);
        let ours = self.edits.0.get(&m.token).copied().unwrap_or(0);
        theirs > ours
    }

    /// The id in the history of the message `m` of a source when no profile showed it: what the profile shows is
    /// built from the profile at every run, so a source adds nothing to it.
    fn known_from_sources(&self, m: &Msg, chat: i64) -> Option<i64> {
        let &(id, ..) = self.in_profile.get(&m.key(chat))?;
        self.only_sources.contains(&id).then_some(id)
    }

    /// 004 FR-010: the message `m` of a source has a time more than a minute away from the same message in
    /// the history (the clocks of two machines); the history keeps its time. The token and the difference in
    /// seconds.
    fn time_apart(&self, m: &Msg, chat: i64) -> Option<(i64, i64)> {
        let &(_, _, ts) = self.in_profile.get(&m.key(chat))?;
        let apart = (m.ts - ts).abs() / 1000;
        (self.mode == Mode::Source && m.token != 0 && ts != 0 && m.ts != 0 && apart > 60).then_some((m.token, apart))
    }
}

/// The time of the latest edit of each edited message of `db` (main, old) by token.
fn edit_times(con: &Connection, lay: Generation, db: &str) -> Result<HashMap<i64, i64>> {
    let mut st = con.prepare(&sql::edit_times(lay, db))?;
    let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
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
            Fate::Kept | Fate::KeptMarked(_) | Fate::Dropped => {}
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

/// What a merge did.
pub(super) struct Merged {
    /// messages of `main` that `old` did not have
    pub(super) new_messages: i64,
    /// messages carried over from `old`
    pub(super) carried: i64,
    /// messages of a source whose time is more than a minute away from the history: (token, seconds)
    pub(super) apart: Vec<(i64, i64)>,
    /// tokens of the messages the owner deleted that left the copy (spec 020)
    pub(super) dropped: Vec<i64>,
}

/// The chats the filter of the copy skips (spec 021): `chats` of the history being built (the profile's
/// numbering), and for an added source `rejected`, its own chats (its numbering) the filter does not take by
/// kind or name; these count only for a chat the history does not have.
#[derive(Default)]
pub(super) struct Skip<'a> {
    pub(super) chats: Option<&'a HashSet<i64>>,
    pub(super) rejected: HashSet<i64>,
}

/// Merges the history attached as `old` (the previous history, or an added source: `mode`) into `main`:
/// research R4 - R6 of 002, R1 of 004.
pub(super) fn merge(
    con: &Connection,
    phone: &str,
    (now_ms, mode, forget): (i64, Mode, &Forget),
    skip: &Skip<'_>,
    source: &str,
) -> Result<Merged> {
    let lay = Generation::of(con, "main")?;
    if Generation::of(con, "old")? != lay {
        return crate::base::error::fail(
            "the previous history has another layout of the tables; it is not carried over",
        );
    }
    let new = load_side(con, "main", phone)?;
    let old = load_side(con, "old", phone)?;
    let mine = load_messages(con, lay, "main")?;
    let mut theirs = load_messages(con, lay, "old")?;
    let mut map = map_sides(&old, &new, &by_tokens(&mine, &theirs));
    let skipped = skip.chats.cloned().unwrap_or_default();
    if mode == Mode::Source {
        // what the filter does not take does not come in from a source (spec 021 FR-005)
        let left_out: HashSet<i64> = map
            .chats
            .iter()
            .filter(|&(o, n)| skipped.contains(n) || (map.kept_chats.contains_key(o) && skip.rejected.contains(o)))
            .map(|(&o, _)| o)
            .collect();
        theirs.retain(|m| !left_out.contains(&m.chat));
        map.kept_chats.retain(|o, _| !left_out.contains(o));
    }
    let before: HashSet<Key> = theirs.iter().map(|m| m.key(map.chat(m.chat))).collect();
    let new_messages = count_of(mine.iter().filter(|m| !before.contains(&m.key(m.chat))).count());

    let judge = Judge::new(con, &mine, &new, (now_ms, mode, forget.clone()), skipped.clone())?;
    let mut event_ids = Ids::new(ids(con, sql::EVENT_IDS)?);
    let fates: Vec<Fated> = theirs.iter().map(|m| judge.fate(m, map.chat(m.chat), &mut event_ids)).collect();
    let apart = theirs.iter().filter_map(|m| judge.time_apart(m, map.chat(m.chat))).collect();
    let picked = pick(con, lay, &fates, &mut event_ids)?;
    copy_rows(con, lay, &map, &picked)?;
    if mode == Mode::Source {
        let known: Vec<(i64, i64)> =
            theirs.iter().filter_map(|m| Some((m.id, judge.known_from_sources(m, map.chat(m.chat))?))).collect();
        fill_sides(con, lay, &known)?;
    }
    carry_viberdb_tables(con, &fates, &picked)?;
    let carried = count_of(fates.iter().filter(|f| matches!(f.fate, Fate::CarriedOver(_))).count());
    match mode {
        Mode::Previous => record_member_changes(con, &old, &new, &map, (now_ms, &skipped))?,
        Mode::Source => mark_from_source(con, &fates, source)?,
    }
    drop_maps(con)?;
    sql::link_likes(con)?;
    let dropped = fates.iter().filter(|f| matches!(f.fate, Fate::Dropped) && f.token != 0).map(|f| f.token).collect();
    Ok(Merged { new_messages, carried, apart, dropped })
}

/// The messages a source brought were not seen in the profile (004 FR-023): a later update from the
/// profile never marks them deleted for their absence there. A message carried over is recorded as brought
/// by `source` (as given to `--add`, spec 021 FR-012); one replaced by a later edit keeps the source that
/// brought it first.
fn mark_from_source(con: &Connection, fates: &[Fated], source: &str) -> Result<()> {
    let mut update = con.prepare("update main.ViberdbOrigin set Profile = 0 where EventID = ?1")?;
    let mut brought = con.prepare("update main.ViberdbOrigin set Source = ?2 where EventID = ?1")?;
    let mut insert = con
        .prepare("insert or ignore into main.ViberdbOrigin (EventID, Token, Profile, Source) values (?1, ?2, 0, ?3)")?;
    for f in fates {
        // a message replaced by a later edit of the source stays one no profile showed
        if let Fate::CarriedOver(to) | Fate::Replaced(to) = f.fate {
            update.execute([to])?;
            insert.execute(rusqlite::params![to, f.token, source])?;
            if let Fate::CarriedOver(_) = f.fate {
                brought.execute(rusqlite::params![to, source])?;
            }
        }
    }
    Ok(())
}
