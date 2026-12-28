//! Chats: names, kinds, members, counts; a chat by id, name or phone.

use std::collections::HashMap;

use serde_json::{Map, Value};

use super::Data;
use super::contacts::Grep;
use super::fold::fold;
use super::phone::PhoneQuery;
use super::time::ts_local;
use crate::base::error::{Result, fail};
use crate::base::json::clean;
use crate::base::sqlite;
use crate::viber::codes::{COMMUNITY, GROUP_FLAG};
use crate::viber::sql;

#[derive(Clone, Debug)]
pub struct Chat {
    pub id: i64,
    pub name: String,
    pub kind: &'static str,
    pub members: usize,
    pub phones: Vec<String>,
    /// the phones of `phones` the output shows (FR-019)
    pub shown_phones: Vec<String>,
    /// the contacts of the other members
    pub others: Vec<i64>,
    pub messages: i64,
    pub first: String,
    pub last: String,
}

impl Chat {
    /// The record of `chats`; `phones`: the other person of a direct chat.
    pub fn json(&self) -> Map<String, Value> {
        let mut d = Map::new();
        d.insert("id".into(), Value::from(self.id));
        d.insert("kind".into(), Value::from(self.kind));
        d.insert("name".into(), Value::from(self.name.clone()));
        d.insert("members".into(), Value::from(self.members));
        d.insert("messages".into(), Value::from(self.messages));
        d.insert("first".into(), Value::from(self.first.clone()));
        d.insert("last".into(), Value::from(self.last.clone()));
        d.insert(
            "phones".into(),
            Value::from(if self.kind == "direct" { self.shown_phones.join(" ") } else { String::new() }),
        );
        d
    }
}

impl Data {
    // --- chats --------------------------------------------------------------------------
    pub fn chats(&self) -> Result<&[Chat]> {
        if let Some(c) = self.chats.get() {
            return Ok(c);
        }
        let chats = self.load_chats(true)?;
        Ok(self.chats.get_or_init(|| chats))
    }

    /// The names of the chats by id, as `chats` shows them; without counting their messages when the chats
    /// are not loaded yet (a search names the chats of its matches only).
    pub(super) fn chat_names(&self) -> Result<HashMap<i64, String>> {
        let named = |c: &Chat| (c.id, c.name.clone());
        Ok(match self.chats.get() {
            Some(chats) => chats.iter().map(named).collect(),
            None => self.load_chats(false)?.iter().map(named).collect(),
        })
    }

    /// The other person of a direct chat; without counting the messages of the chats when they are not loaded
    /// yet (the avatar of a direct chat is the other person's, asked once per row of the list).
    pub fn direct_other(&self, chat: i64) -> Result<Option<i64>> {
        let other = |c: &Chat| match (c.kind, c.others.as_slice()) {
            ("direct", [o]) => Some(*o),
            _ => None,
        };
        Ok(match self.chats.get() {
            Some(chats) => chats.iter().find(|c| c.id == chat).and_then(other),
            None => self.load_chats(false)?.iter().find(|c| c.id == chat).and_then(other),
        })
    }

    /// The members of each chat.
    fn members(&self) -> Result<HashMap<i64, Vec<i64>>> {
        let mut members: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut st = self.con.prepare(sql::MEMBERS)?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            if let (Some(chat), Some(contact)) =
                (sqlite::json(r.get_ref(0)?).as_i64(), sqlite::json(r.get_ref(1)?).as_i64())
            {
                members.entry(chat).or_default().push(contact);
            }
        }
        Ok(members)
    }

    /// The chats; with `stats` their messages counted, with the first and the last time.
    fn load_chats(&self, stats: bool) -> Result<Vec<Chat>> {
        let members = self.members()?;
        let counted = stats;
        let mut stats: HashMap<i64, (i64, Value, Value)> = HashMap::new();
        if counted {
            let mut st = self.con.prepare(&sql::chat_stats(self.layout))?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                if let Some(chat) = sqlite::json(r.get_ref(0)?).as_i64() {
                    stats.insert(chat, (r.get(1)?, sqlite::json(r.get_ref(2)?), sqlite::json(r.get_ref(3)?)));
                }
            }
        }
        let mut out = Vec::new();
        // ChatInfo.Flags bit 4 marks a group (checked on 27.x and 29.x: every named chat has it, every
        // chat without it has exactly two members); groups without a name and with 0-1 members left
        // have only this mark
        let mut st = self.con.prepare(&sql::chats(self.layout))?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
            let group_flag = sqlite::json(r.get_ref(2)?).as_i64().is_some_and(|f| f & GROUP_FLAG != 0);
            let others: Vec<i64> = members
                .get(&id)
                .map(|m| m.iter().copied().filter(|&c| c != self.self_id).collect())
                .unwrap_or_default();
            let mut name = clean(&sqlite::text(r.get_ref(1)?));
            let community = sqlite::json(r.get_ref(3)?).as_i64() == Some(COMMUNITY);
            let kind = if community {
                "community"
            } else if group_flag || !name.is_empty() || others.len() > 1 {
                "group"
            } else {
                "direct"
            };
            if name.is_empty() {
                let names: Vec<String> =
                    others.iter().map(|&c| self.contact_name(&Value::from(c))).filter(|n| !n.is_empty()).collect();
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
                shown_phones: others
                    .iter()
                    .filter_map(|&c| self.contact(c).and_then(|c| self.shown_phone(c)))
                    .map(str::to_string)
                    .collect(),
                others,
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
        if let Some(c) = spec_id(spec).and_then(|id| chats.iter().find(|c| c.id == id)) {
            return Ok(c.clone());
        }
        let low = fold(spec);
        let exact: Vec<&Chat> = chats.iter().filter(|c| fold(&c.name) == low).collect();
        if exact.len() == 1 {
            return Ok(exact[0].clone());
        }
        if let Some(phone) = PhoneQuery::parse(spec).filter(PhoneQuery::is_whole) {
            let byphone: Vec<&Chat> =
                chats.iter().filter(|c| c.kind == "direct" && c.phones.iter().any(|p| phone.matches(p))).collect();
            if byphone.len() == 1 {
                return Ok(byphone[0].clone());
            }
        }
        let part: Vec<&Chat> = chats.iter().filter(|c| fold(&c.name).contains(&low)).collect();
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

    /// The chats a filter of the backup names by `spec` (spec 021): the chat of that id when `ids` (ids belong
    /// to the profile of this machine), every chat of that exact name (case and "ё" folded), or the direct
    /// chats with that whole phone; a part of a name names nothing.
    pub fn chats_named(&self, spec: &str, ids: bool) -> Result<Vec<i64>> {
        let chats = self.chats()?;
        let spec = spec.trim();
        if ids && let Some(c) = spec_id(spec).and_then(|id| chats.iter().find(|c| c.id == id)) {
            return Ok(vec![c.id]);
        }
        let low = fold(spec);
        let exact: Vec<i64> = chats.iter().filter(|c| fold(&c.name) == low).map(|c| c.id).collect();
        if !exact.is_empty() {
            return Ok(exact);
        }
        Ok(match PhoneQuery::parse(spec).filter(PhoneQuery::is_whole) {
            Some(phone) => chats
                .iter()
                .filter(|c| c.kind == "direct" && c.phones.iter().any(|p| phone.matches(p)))
                .map(|c| c.id)
                .collect(),
            None => Vec::new(),
        })
    }

    /// What a chat matched `--grep` by (FR-004, FR-022): `name` (the chat, or the names of the other
    /// person of a direct chat), `phone` (of the other person), `member` (a name or phone of a member of a
    /// group).
    pub fn chat_grep(&self, c: &Chat, g: &Grep) -> Option<&'static str> {
        let others = || c.others.iter().filter_map(|&id| self.contact(id));
        let direct = c.kind == "direct";
        if g.name(&c.name) || (direct && others().any(|o| o.named(g))) {
            Some("name")
        } else if direct && others().any(|o| g.phone(&o.phone)) {
            Some("phone")
        } else if !direct && others().any(|o| o.named(g) || g.phone(&o.phone)) {
            Some("member")
        } else {
            None
        }
    }

    /// The name of a chat (as `chats` shows it).
    pub fn chat_name(&self, id: i64) -> Result<String> {
        Ok(self.chats()?.iter().find(|c| c.id == id).map(|c| c.name.clone()).unwrap_or_default())
    }
}

/// The id a chat or contact is named by: up to 8 digits, with a minus for the ids a backup copy gives to what
/// the profile lacks.
pub(super) fn spec_id(spec: &str) -> Option<i64> {
    let digits = spec.strip_prefix('-').unwrap_or(spec);
    (!digits.is_empty() && digits.len() < 9 && digits.chars().all(|c| c.is_ascii_digit())).then(|| spec.parse().ok())?
}
