//! The contacts and chats of the profile and of the previous history, and how those of the previous
//! history are matched in the new one (research R4); the journal of members (R6).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rusqlite::Connection;

use super::Ids;
use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::codes::{COMMUNITY, GROUP_FLAG};
use crate::viber::merge as sql;

/// How a chat is recognized in another numbering: a group or community by its token, a direct chat by
/// the other person (research R4).
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) enum ChatKey {
    Token(String),
    Direct(i64),
    Other,
}

/// Contacts and chats of one side (main: the profile, old: the previous history).
#[derive(Default)]
pub(super) struct Side {
    /// ContactID -> the keys that name a person (Viber keeps each unique): MID, EncryptedMID, the digits
    /// of Number, in this order; empty for a contact without any
    pub(super) contacts: BTreeMap<i64, Vec<String>>,
    pub(super) by_identity: HashMap<String, i64>,
    pub(super) chats: BTreeMap<i64, ChatKey>,
    pub(super) members: HashMap<i64, BTreeSet<i64>>,
    pub(super) communities: HashSet<i64>,
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

pub(super) fn load_side(con: &Connection, schema: &str, phone: &str) -> Result<Side> {
    let mut side = Side::default();
    let self_id = load_contacts(con, schema, phone, &mut side)?;
    side.members = load_members(con, schema)?;
    load_chats(con, schema, self_id, &mut side)?;
    Ok(side)
}

/// The contacts of a side and their keys; returns the ContactID of the owner (the contact with the
/// number of the account, else 1).
fn load_contacts(con: &Connection, schema: &str, phone: &str, side: &mut Side) -> Result<i64> {
    let mut self_id = 1;
    let mut st = con.prepare(&sql::contacts(con, schema)?)?;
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
    let mut st = con.prepare(&sql::members(schema))?;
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
    let mut st = con.prepare(&sql::chats(con, schema)?)?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
        let token = sqlite::text(r.get_ref(1)?);
        let group = sqlite::json(r.get_ref(2)?).as_i64().is_some_and(|f| f & GROUP_FLAG != 0);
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

/// Old id -> id in the new history for every contact and chat of the previous history, and which of
/// them are carried over (not in the profile).
pub(super) struct Mapping {
    pub(super) contacts: BTreeMap<i64, i64>,
    pub(super) kept_contacts: BTreeMap<i64, i64>,
    pub(super) chats: BTreeMap<i64, i64>,
    pub(super) kept_chats: BTreeMap<i64, i64>,
}

impl Mapping {
    /// The id of a chat of the previous history in the new one.
    pub(super) fn chat(&self, old: i64) -> i64 {
        self.chats.get(&old).copied().unwrap_or(old)
    }
}

/// `by_tokens`: old chat -> the one new chat that has messages of it, for a chat its key does not find.
pub(super) fn map_sides(old: &Side, new: &Side, by_tokens: &HashMap<i64, i64>) -> Mapping {
    let free = (Ids::new(new.contacts.keys().copied().collect()), Ids::new(new.chats.keys().copied().collect()));
    map_sides_with(old, new, by_tokens, free)
}

/// `map_sides` with the ids to give to the contacts and the chats carried over.
pub(super) fn map_sides_with(
    old: &Side,
    new: &Side,
    by_tokens: &HashMap<i64, i64>,
    (mut contact_ids, mut chat_ids): (Ids, Ids),
) -> Mapping {
    let mut m = Mapping {
        contacts: BTreeMap::new(),
        kept_contacts: BTreeMap::new(),
        chats: BTreeMap::new(),
        kept_chats: BTreeMap::new(),
    };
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
    for (&id, key) in &old.chats {
        let key = match key {
            ChatKey::Direct(c) => ChatKey::Direct(m.contacts.get(c).copied().unwrap_or(*c)),
            other => other.clone(),
        };
        let found = match key {
            ChatKey::Other => (new.chats.get(&id) == Some(&ChatKey::Other)).then_some(id),
            ref k => index.get(k).copied(),
        }
        .or_else(|| same_by_messages(old, new, &mut m, id, by_tokens));
        let to = found.unwrap_or_else(|| {
            let to = chat_ids.take(id);
            m.kept_chats.insert(id, to);
            to
        });
        m.chats.insert(id, to);
    }
    m
}

/// The new chat a direct chat (or one without a key) of the previous history is by its messages, when its key
/// finds none: a chat of the same kind; the other person of a direct chat, carried over as a contact of its
/// own until now, becomes the person of that chat (004 FR-006).
fn same_by_messages(old: &Side, new: &Side, m: &mut Mapping, id: i64, by_tokens: &HashMap<i64, i64>) -> Option<i64> {
    let to = *by_tokens.get(&id)?;
    match (old.chats.get(&id)?, new.chats.get(&to)?) {
        (ChatKey::Direct(person), ChatKey::Direct(there)) => {
            if m.kept_contacts.remove(person).is_some() {
                m.contacts.insert(*person, *there);
            }
            Some(to)
        }
        (ChatKey::Other, ChatKey::Other) => Some(to),
        _ => None,
    }
}

/// The journal of members (FR-029, research R6): for every chat of the profile that the previous history
/// had too, who joined and who left since.
pub(super) fn record_member_changes(
    con: &Connection,
    old: &Side,
    new: &Side,
    map: &Mapping,
    (now_ms, skipped): (i64, &HashSet<i64>),
) -> Result<()> {
    let mut st =
        con.prepare("insert into main.ViberdbMembers (ChatID, ContactID, Change, Noticed) values (?1, ?2, ?3, ?4)")?;
    for (old_chat, to) in &map.chats {
        // a chat the filter of the copy skips keeps the journal it had (spec 021 FR-004)
        if map.kept_chats.contains_key(old_chat) || !new.chats.contains_key(to) || skipped.contains(to) {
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
