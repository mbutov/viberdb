//! One person Viber keeps as two contacts, each with a one-to-one chat (spec 023 US3): found by what the copy
//! knows, joined when the owner asked for it. The same name is no proof.

use std::collections::{BTreeSet, HashMap};

use rusqlite::Connection;

use super::guard::lost;
use crate::backup::history::messages::{Msg, load_messages};
use crate::backup::history::sides::{ChatKey, Side, load_side};
use crate::base::error::{Result, fail};
use crate::viber::restore as sql;
use crate::viber::schema::Generation;

/// Why the two are taken for one person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proof {
    /// the copy has them as one contact, or their messages in one chat
    Copy,
    /// only the names are the same
    Name,
}

/// Two one-to-one chats of one person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// the chat that stays when they are joined, and the other one
    pub chats: (i64, i64),
    /// the name of the person, if any
    pub name: String,
    pub proof: Proof,
    /// messages of the chat that goes
    pub messages: i64,
    pub joined: bool,
}

/// The contacts and one-to-one chats of `main` as they are now.
struct People {
    side: Side,
    /// ContactID -> the one-to-one chat with messages
    chat_of: HashMap<i64, i64>,
    messages: HashMap<i64, i64>,
    names: HashMap<i64, [String; 2]>,
}

impl People {
    fn of(con: &Connection, phone: &str) -> Result<People> {
        let side = load_side(con, "main", phone)?;
        let mut st = con.prepare(sql::PER_CHAT)?;
        let messages: HashMap<i64, i64> =
            st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        let mut st = con.prepare(sql::NAMES)?;
        let names = st
            .query_map([], |r| Ok((r.get(0)?, [r.get(1)?, r.get(2)?])))?
            .collect::<rusqlite::Result<HashMap<i64, [String; 2]>>>()?;
        let mut chat_of = HashMap::new();
        for (id, key) in &side.chats {
            if let (ChatKey::Direct(person), true) = (key, messages.contains_key(id)) {
                chat_of.entry(*person).or_insert(*id);
            }
        }
        Ok(People { side, chat_of, messages, names })
    }

    fn keys(&self, person: i64) -> &[String] {
        self.side.contacts.get(&person).map_or(&[], Vec::as_slice)
    }

    fn has_number(&self, person: i64) -> bool {
        self.keys(person).iter().any(|k| k.starts_with("n:"))
    }

    /// Both have a chat with messages, and no key of one kind differs (two numbers are two people, or one with
    /// two numbers: not for viberdb to say).
    fn may_be_one(&self, a: i64, b: i64) -> bool {
        let kind = |k: &String| k.split(':').next().unwrap_or_default().to_string();
        let differ = self.keys(a).iter().any(|x| self.keys(b).iter().any(|y| kind(x) == kind(y) && x != y));
        a != b && !differ && self.chat_of.contains_key(&a) && self.chat_of.contains_key(&b)
    }

    /// The pair with the contact that stays first: the one with the number, else the older one.
    fn ordered(&self, a: i64, b: i64) -> (i64, i64) {
        match (self.has_number(a), self.has_number(b)) {
            (true, false) => (a, b),
            (false, true) => (b, a),
            _ => (a.min(b), a.max(b)),
        }
    }

    fn name(&self, a: i64, b: i64) -> String {
        [a, b].iter().filter_map(|p| self.names.get(p)).flatten().find(|n| !n.is_empty()).cloned().unwrap_or_default()
    }

    /// The pairs of people `theirs`, the contacts and messages of the copy, prove to be one.
    fn proved(&self, old: &Side, theirs: &[Msg], mine: &[Msg]) -> BTreeSet<(i64, i64)> {
        let mut same: HashMap<i64, BTreeSet<i64>> = HashMap::new();
        for (id, keys) in &old.contacts {
            let found = keys.iter().filter_map(|k| self.side.by_identity.get(k).copied());
            same.entry(*id).or_default().extend(found);
        }
        // a chat of the copy whose messages are in two chats here
        let at: HashMap<i64, i64> = mine.iter().filter(|m| m.token != 0).map(|m| (m.token, m.chat)).collect();
        for m in theirs {
            let there = at.get(&m.token).and_then(|c| self.side.chats.get(c));
            if let (Some(ChatKey::Direct(person)), Some(ChatKey::Direct(here))) = (old.chats.get(&m.chat), there) {
                same.entry(*person).or_default().insert(*here);
            }
        }
        same.values()
            .filter_map(|p| match p.iter().copied().collect::<Vec<i64>>()[..] {
                [a, b] if self.may_be_one(a, b) => Some(self.ordered(a, b)),
                _ => None,
            })
            .collect()
    }

    /// The pairs that only have a name in common: one known by the number, the other not.
    fn alike(&self) -> BTreeSet<(i64, i64)> {
        let mut by_name: HashMap<String, BTreeSet<i64>> = HashMap::new();
        for &person in self.chat_of.keys() {
            for n in self.names.get(&person).into_iter().flatten().filter(|n| !n.trim().is_empty()) {
                by_name.entry(n.trim().to_lowercase()).or_default().insert(person);
            }
        }
        by_name
            .values()
            .filter_map(|p| match p.iter().copied().collect::<Vec<i64>>()[..] {
                [a, b] if self.has_number(a) != self.has_number(b) && self.may_be_one(a, b) => Some(self.ordered(a, b)),
                _ => None,
            })
            .collect()
    }

    fn pair(&self, (a, b): (i64, i64), proof: Proof) -> Pair {
        let chats = (self.chat_of[&a], self.chat_of[&b]);
        let messages = self.messages.get(&chats.1).copied().unwrap_or(0);
        Pair { chats, name: self.name(a, b), proof, messages, joined: false }
    }
}

/// The split chats of `main` after the messages were added; with `join` the proved ones become one.
pub(super) fn settle(con: &Connection, phone: &str, old: &Side, theirs: &[Msg], join: bool) -> Result<Vec<Pair>> {
    let people = People::of(con, phone)?;
    let mine = load_messages(con, Generation::of(con, "main")?, "main")?;
    let proved = people.proved(old, theirs, &mine);
    let mut out = Vec::new();
    let mut taken = BTreeSet::new();
    let before = lost(con)?;
    for &(a, b) in &proved {
        let mut pair = people.pair((a, b), Proof::Copy);
        // a person of two pairs is left for the owner to see
        if join && taken.insert(a) && taken.insert(b) {
            sql::join(con, (a, pair.chats.0), (b, pair.chats.1))?;
            pair.joined = true;
        }
        out.push(pair);
    }
    if lost(con)? != before {
        return fail("joining chats would lose messages; no file was written");
    }
    out.extend(people.alike().difference(&proved).map(|&p| people.pair(p, Proof::Name)));
    Ok(out)
}
