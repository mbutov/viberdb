//! `members CHAT`: who is in a chat, with the role, the messages and the last one (spec 008); `--all` adds former
//! members and authors who are not in the list; `--history` the joins and leaves Viber keeps and a backup
//! copy noticed.

use std::collections::{HashMap, HashSet};

use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::render::chars;
use super::{Ctx, Status};
use crate::base::error::{Result, fail};
use crate::history::{Chat, Data, MemberChange, Query, ts_local};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the chat: id, name, part of the name or phone of a direct chat
    pub chat: String,
    /// also former members, those who left (in a backup copy) and authors who are not in the list
    #[arg(long)]
    pub all: bool,
    /// only these roles: member, admin, watcher, limited, former, roleN (comma separated or repeated)
    #[arg(long, value_name = "ROLE", value_delimiter = ',')]
    pub role: Vec<String>,
    /// the order (default: admins first, then by name)
    #[arg(long, value_enum)]
    pub sort: Option<Sort>,
    /// the joins, leaves and removals instead of the members
    #[arg(long, conflicts_with_all = ["all", "role", "sort"])]
    pub history: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Sort {
    Messages,
    Last,
    Name,
}

/// The name of a role code (FR-007): there is no owner role, Viber keeps none.
pub fn role_name(code: Option<i64>) -> String {
    match code {
        Some(0) => "former".into(),
        Some(1) | None => "member".into(),
        Some(2) => "admin".into(),
        Some(3) => "watcher".into(),
        Some(4) => "limited".into(),
        Some(n) => format!("role{n}"),
    }
}

/// Whether `role_name` gives this name.
fn is_role(name: &str) -> bool {
    (0..=4).any(|c| role_name(Some(c)) == name) || name.strip_prefix("role").is_some_and(|n| n.parse::<i64>().is_ok())
}

/// A row of the members.
struct Member {
    contact: i64,
    role: String,
    is_member: bool,
    messages: u64,
    last: Option<i64>,
    left_noticed: Option<i64>,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let roles: Vec<&str> = p.role.iter().map(|r| r.trim()).filter(|r| !r.is_empty()).collect();
    if let Some(r) = roles.iter().find(|r| !is_role(r)) {
        return fail(format!("unknown role '{r}'; roles: member, admin, watcher, limited, former, roleN"));
    }
    let o = ctx.open(sink)?;
    let data = &o.data;
    let chat = data.resolve_chat(&p.chat)?;
    if chat.kind == "community" || chat.members > 5000 {
        sink.note("viberdb: the list of members of a community or a channel may be incomplete in the database");
    }
    if p.history {
        return history(data, &chat, sink);
    }
    let mut members = members(data, &chat, p.all)?;
    members.retain(|m| roles.is_empty() || roles.contains(&m.role.as_str()));
    let name_of = |m: &Member| data.name_of(m.contact).to_lowercase();
    match p.sort {
        None => members.sort_by(|a, b| (b.role == "admin").cmp(&(a.role == "admin")).then(name_of(a).cmp(&name_of(b)))),
        Some(Sort::Name) => members.sort_by_key(name_of),
        Some(Sort::Messages) => members.sort_by(|a, b| b.messages.cmp(&a.messages).then(name_of(a).cmp(&name_of(b)))),
        Some(Sort::Last) => members.sort_by(|a, b| b.last.cmp(&a.last).then(name_of(a).cmp(&name_of(b)))),
    }
    let mut columns = vec!["contact_id", "name", "client_name", "phone", "me", "role", "messages", "last", "is_member"];
    if p.all {
        columns.push("left_noticed");
    }
    sink.columns(&columns);
    for m in &members {
        sink.record(&row(data, m))?;
    }
    Ok(Status::Ok)
}

/// The members of a chat: the list of the database (former ones only with `all`), with their messages; with
/// `all` also those a backup copy noticed leaving and the authors who are not in the list (FR-002, FR-005,
/// FR-014).
fn members(data: &Data, chat: &Chat, all: bool) -> Result<Vec<Member>> {
    let roles = data.roles()?;
    let mut counts: HashMap<i64, (u64, i64)> = HashMap::new();
    data.messages(&Query { chat_ids: Some(&[chat.id]), ..Default::default() }, |m| {
        if let Some(w) = m.sender_id {
            let c = counts.entry(w).or_insert((0, 0));
            c.0 += 1;
            c.1 = c.1.max(m.ts_ms());
        }
        Ok(())
    })?;
    let count = |id: i64| counts.get(&id).map_or((0, None), |c| (c.0, Some(c.1)));
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut listed: Vec<(i64, Option<i64>)> =
        roles.iter().filter(|((c, _), _)| *c == chat.id).map(|((_, contact), r)| (*contact, *r)).collect();
    listed.sort_unstable();
    for (contact, role) in listed {
        let role = role_name(role);
        let is_member = role != "former";
        seen.insert(contact);
        if !is_member && !all {
            continue;
        }
        let (messages, last) = count(contact);
        out.push(Member { contact, role, is_member, messages, last, left_noticed: None });
    }
    if !all {
        return Ok(out);
    }
    // left, as a backup copy noticed: the last change of each contact
    let mut last_change: HashMap<i64, MemberChange> = HashMap::new();
    for ch in data.noticed_members(chat.id)? {
        last_change.insert(ch.contact, ch);
    }
    let mut left: Vec<&MemberChange> =
        last_change.values().filter(|c| c.change == "left" && !seen.contains(&c.contact)).collect();
    left.sort_by_key(|c| c.contact);
    for ch in left {
        seen.insert(ch.contact);
        let (messages, last) = count(ch.contact);
        out.push(Member {
            contact: ch.contact,
            role: "former".into(),
            is_member: false,
            messages,
            last,
            left_noticed: Some(ch.ts),
        });
    }
    let mut authors: Vec<i64> = counts.keys().copied().filter(|c| !seen.contains(c)).collect();
    authors.sort_unstable();
    for contact in authors {
        let (messages, last) = count(contact);
        out.push(Member { contact, role: String::new(), is_member: false, messages, last, left_noticed: None });
    }
    Ok(out)
}

fn time(ms: Option<i64>) -> Value {
    ms.map_or(Value::from(""), |t| Value::from(ts_local(&Value::from(t))))
}

fn row(data: &Data, m: &Member) -> Row {
    let person = data.contact(m.contact);
    let mut json = Map::new();
    json.insert("contact_id".into(), Value::from(m.contact));
    let name = data.name_of(m.contact);
    json.insert("name".into(), Value::from(name.clone()));
    json.insert("client_name".into(), Value::from(person.map(|c| c.client_name.clone()).unwrap_or_default()));
    json.insert("phone".into(), Value::from(person.and_then(|c| data.shown_phone(c)).unwrap_or_default()));
    json.insert("me".into(), Value::Bool(m.contact == data.self_id));
    json.insert("role".into(), Value::from(m.role.clone()));
    json.insert("messages".into(), Value::from(m.messages));
    json.insert("last".into(), time(m.last));
    json.insert("is_member".into(), Value::Bool(m.is_member));
    if let Some(t) = m.left_noticed {
        json.insert("left_noticed".into(), time(Some(t)));
    }
    let text = format!(
        "{:>6}  {:8}  {:>6}  {:16}  {name}{}",
        m.contact,
        if m.role.is_empty() { "-" } else { &m.role },
        m.messages,
        chars(json["last"].as_str().unwrap_or_default(), 16),
        if m.is_member { "" } else { "  (not in the list)" }
    );
    Row { json, text }
}

/// A membership event (FR-009): when, who, what, by whom; `noticed` when a backup copy noticed it.
struct Event {
    ts: i64,
    contact: Option<i64>,
    action: &'static str,
    by: Option<i64>,
    noticed: bool,
}

/// The service messages of membership (FR-009): 66 and 67 a member added (by the author), 69 removed (by the
/// author, an admin), 77 left (by themselves; the first MID is the author); `Body` names the members by MID.
fn kept_by_viber(data: &Data, chat: &Chat) -> Result<Vec<Event>> {
    let by_mid = data.contacts_by_mid()?;
    let mut out = Vec::new();
    for m in data.membership_messages(chat.id)? {
        let action = match m.code {
            66 | 67 => "joined",
            69 => "removed",
            _ => "left",
        };
        let author = if m.outgoing { Some(data.self_id) } else { m.author };
        let mids: Vec<&str> = m.body.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        let members: Vec<&str> = if action == "left" { mids.into_iter().take(1).collect() } else { mids };
        for mid in members {
            let contact = by_mid.get(mid).copied();
            let by = if action == "left" { contact } else { author };
            out.push(Event { ts: m.ts, contact, action, by, noticed: false });
        }
    }
    Ok(out)
}

/// `--history`: the events of Viber, then those a backup copy noticed that Viber does not have (FR-015), in time
/// order.
fn history(data: &Data, chat: &Chat, sink: &mut dyn Sink) -> Result<Status> {
    let mut events = kept_by_viber(data, chat)?;
    let same = |a: &str, b: &str| a == b || (a != "joined" && b != "joined");
    let mut noticed: Vec<Event> = Vec::new();
    let changes = data.noticed_members(chat.id)?;
    for (i, ch) in changes.iter().enumerate() {
        let action: &'static str = if ch.change == "joined" { "joined" } else { "left" };
        // the previous change of this contact the copy noticed: a Viber event after it explains this one
        let before = changes[..i].iter().rev().find(|c| c.contact == ch.contact).map_or(i64::MIN, |c| c.ts);
        let explained = events
            .iter()
            .any(|e| e.contact == Some(ch.contact) && same(e.action, action) && e.ts <= ch.ts && e.ts > before);
        if !explained {
            noticed.push(Event { ts: ch.ts, contact: Some(ch.contact), action, by: None, noticed: true });
        }
    }
    events.extend(noticed);
    events.sort_by_key(|e| e.ts);
    for e in &events {
        let name = |id: Option<i64>| id.map_or_else(String::new, |i| data.name_of(i));
        let mut json = Map::new();
        json.insert("time".into(), time(Some(e.ts)));
        json.insert("ts".into(), Value::from(e.ts));
        json.insert("contact_id".into(), e.contact.map_or(Value::Null, Value::from));
        json.insert("name".into(), Value::from(name(e.contact)));
        json.insert("action".into(), Value::from(e.action));
        json.insert("by_contact_id".into(), e.by.map_or(Value::Null, Value::from));
        json.insert("by".into(), Value::from(name(e.by)));
        json.insert("noticed".into(), Value::Bool(e.noticed));
        let text = format!(
            "{}  {:8}  {}{}{}",
            json["time"].as_str().unwrap_or_default(),
            e.action,
            name(e.contact),
            if e.by.is_some() && e.by != e.contact { format!("  (by {})", name(e.by)) } else { String::new() },
            if e.noticed { "  (noticed by the backup copy)" } else { "" }
        );
        sink.record(&Row { json, text })?;
    }
    Ok(Status::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles() {
        let names: Vec<String> =
            [Some(0), Some(1), Some(2), Some(3), Some(4), Some(9), None].into_iter().map(role_name).collect();
        assert_eq!(names, ["former", "member", "admin", "watcher", "limited", "role9", "member"]);
    }
}
