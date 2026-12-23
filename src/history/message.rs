//! Messages: the query, the record of a message as JSON, edits and marks of a backup copy.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use rusqlite::Connection;
use serde_json::{Map, Value};

use super::Data;
use super::record::{Deletion, Message};
use super::search::Matcher;
use super::time::ts_local;
use crate::base::error::Result;
use crate::base::hash::hex;
use crate::base::json::{plain, truthy};
use crate::base::sqlite;
use crate::viber::codes::{EVENT_REACTION, FORWARD_INFO, FORWARDED_CLIENT_FLAG, FORWARDED_FLAG, TypeSet, message_type};
use crate::viber::sql::{self, NOT_A_SHOWN_EDIT};

/// fileInfo.FileHash (base64 of md5) as hex; "" when it is absent or malformed.
pub fn md5_hex(file_hash: Option<&Value>) -> String {
    match file_hash.and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(s) => base64::engine::general_purpose::STANDARD.decode(s).map(|b| hex(&b)).unwrap_or_default(),
        None => String::new(),
    }
}

/// Who wrote the messages a query takes (`search --from`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Author {
    /// the owner: outgoing messages
    Me,
    /// incoming messages of these contacts (one person may have several, by one phone)
    Contacts(Vec<i64>),
}

#[derive(Default)]
pub struct Query<'a> {
    /// these chats only; an empty list finds nothing
    pub chat_ids: Option<&'a [i64]>,
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// the pattern of a search: only the messages that match it
    pub matcher: Option<&'a Matcher>,
    pub limit: Option<i64>,
    pub reactions: bool,
    pub newest_first: bool,
    pub from: Option<&'a Author>,
    /// these codes only (`search --type`)
    pub types: Option<&'a TypeSet>,
    /// only messages deleted in Viber (type `deleted`, or marked in a backup copy)
    pub deleted: bool,
}

/// A message a search found and where it matched (`text`, `file_name`, ...; None without a pattern).
pub struct Hit {
    pub message: Message,
    pub field: Option<&'static str>,
}

impl Data {
    // --- messages -----------------------------------------------------------------------
    /// Calls `each` for every message matching the query, in time order (or newest first).
    pub fn messages(&self, q: &Query<'_>, mut each: impl FnMut(Message) -> Result<()>) -> Result<()> {
        self.scan(q, true, |h| each(h.message)).map(|_| ())
    }

    /// Calls `each` for the messages of the query up to its limit and counts all of them (`search`: the
    /// number of matches beyond --limit, FR-014).
    pub fn search(&self, q: &Query<'_>, each: impl FnMut(Hit) -> Result<()>) -> Result<usize> {
        self.scan(q, false, each)
    }

    /// The conditions of a query on the normalized subquery `e`, with their arguments.
    fn conditions(&self, q: &Query<'_>) -> (Vec<String>, Vec<rusqlite::types::Value>) {
        let mut wheres: Vec<String> = Vec::new();
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        match q.chat_ids {
            Some([]) => wheres.push("0".into()),
            Some(ids) => {
                wheres.push(format!("e.ChatID in ({})", vec!["?"; ids.len()].join(",")));
                args.extend(ids.iter().map(|&i| i.into()));
            }
            None => {}
        }
        if let Some(since) = q.since.filter(|&t| t != 0) {
            wheres.push("e.TimeStamp >= ?".into());
            args.push(since.into());
        }
        if let Some(until) = q.until.filter(|&t| t != 0) {
            wheres.push("e.TimeStamp < ?".into());
            args.push(until.into());
        }
        match q.from {
            Some(Author::Me) => wheres.push("e.Direction = 1".into()),
            Some(Author::Contacts(ids)) => {
                let list: Vec<String> = ids.iter().map(i64::to_string).collect();
                wheres.push(format!("e.Direction = 0 and e.ContactID in ({})", list.join(",")));
            }
            None => {}
        }
        if let Some(t) = q.types {
            wheres.push(sql::type_condition(t));
        }
        if q.deleted {
            wheres.push(sql::deleted_condition(!self.deleted.is_empty()));
        }
        // an edit is an event of its own (Info.edit.token names the original, which already shows the new
        // text): left out when the original is there
        wheres.push(NOT_A_SHOWN_EDIT.to_string());
        (wheres, args)
    }

    /// The keys (time, event id) of the messages of a query, in time order.
    pub(super) fn keys(&self, q: &Query<'_>) -> Result<Vec<(i64, i64)>> {
        let (wheres, args) = self.conditions(q);
        let sql = format!(
            "select e.TimeStamp, e.EventID from {} e where {} order by e.TimeStamp, e.EventID",
            sql::messages(self.layout, None),
            wheres.join(" and ")
        );
        let mut st = self.con.prepare(&sql)?;
        let keys = st
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok((r.get::<_, Option<i64>>(0)?.unwrap_or(0), r.get::<_, Option<i64>>(1)?.unwrap_or(0)))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(keys)
    }

    /// The rows of a query: with `sql_limit` the limit cuts the query, else every row is looked at and
    /// counted, and only the first `limit` become messages.
    fn scan(&self, q: &Query<'_>, sql_limit: bool, mut each: impl FnMut(Hit) -> Result<()>) -> Result<usize> {
        let (wheres, args) = self.conditions(q);
        let mut sql = format!(
            // EventID breaks ties of the same time, so that --last N cuts where the full output does
            "select * from {} e where {} order by e.TimeStamp {dir}, e.EventID {dir}",
            sql::messages(self.layout, q.reactions.then_some(self.self_id)),
            wheres.join(" and "),
            dir = if q.newest_first { "desc" } else { "asc" }
        );
        let limit = q.limit.filter(|&l| l > 0).and_then(|l| usize::try_from(l).ok());
        if let (Some(l), true) = (limit, sql_limit) {
            sql += &format!(" limit {l}");
        }
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let edited = self.edited()?;
        let mut st = self.con.prepare(&sql)?;
        let mut rows = st.query(rusqlite::params_from_iter(args))?;
        let mut n = 0;
        while let Some(r) = rows.next()? {
            let field = match q.matcher {
                Some(m) => match m.field(&sqlite::text(r.get_ref(8)?), &sqlite::text(r.get_ref(9)?)) {
                    Some(f) => Some(f),
                    None => continue,
                },
                None => None,
            };
            n += 1;
            if limit.is_some_and(|l| n > l) {
                continue;
            }
            let cols: Vec<Value> =
                (0..sql::MESSAGE_COLUMNS).map(|i| r.get_ref(i).map(sqlite::json)).collect::<rusqlite::Result<_>>()?;
            let mut m = self.message(&cols, &names);
            m.edited = m.token.as_i64().is_some_and(|t| edited.contains(&t));
            if let Some((noticed, scope)) = self.deleted.get(&m.event_id)
                && m.kind != "reaction"
            {
                m.deleted = Some(Deletion { noticed: ts_local(&Value::from(*noticed)), scope: scope.clone() });
            }
            each(Hit { message: m, field })?;
        }
        Ok(n)
    }

    /// Tokens of the messages that were edited.
    fn edited(&self) -> Result<&HashSet<i64>> {
        if let Some(e) = self.edited.get() {
            return Ok(e);
        }
        let mut st = self.con.prepare(&sql::edited(self.layout))?;
        let set = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<HashSet<i64>>>()?;
        Ok(self.edited.get_or_init(|| set))
    }

    /// Columns: EventID, TimeStamp, Direction, etype, ChatID, ContactID, Token, mtype, Body, Info,
    /// PayloadPath, ThumbnailPath, flag, cflag (`sql::MESSAGE_COLUMNS`); not edited, no mark of a backup
    /// copy.
    pub(super) fn message(&self, c: &[Value], chat_names: &HashMap<i64, String>) -> Message {
        let [id, ts, direction, etype, chat_id, contact_id, token, mtype, body, info, payload, thumb, flag, cflag] = c
        else {
            unreachable!("the subquery of messages has 14 columns")
        };
        let info: Map<String, Value> = match info.as_str().filter(|s| !s.is_empty()).map(serde_json::from_str) {
            Some(Ok(Value::Object(m))) => m,
            _ => Map::new(),
        };
        let fi = match info.get("fileInfo") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        let kind = kind(etype, mtype);
        let quote = match info.get("quote") {
            Some(Value::Object(m)) => Some(m),
            _ => None,
        };
        let from_quote = |k: &str| quote.and_then(|q| q.get(k)).cloned().unwrap_or(Value::Null);
        let outgoing = direction.as_f64() == Some(1.0);
        let sender_phone = if outgoing {
            Some(String::new())
        } else {
            match contact_id.as_i64().and_then(|i| self.contact(i)) {
                Some(c) => self.shown_phone(c).map(str::to_string),
                None => Some(String::new()),
            }
        };
        let path_or_empty = |v: &Value| if truthy(v) { v.clone() } else { Value::from("") };
        // a message whose content Viber erased may have lost the mark with it
        let forwarded = (kind != "deleted").then(|| {
            info.contains_key(FORWARD_INFO)
                || flag.as_i64().is_some_and(|f| f & FORWARDED_FLAG != 0)
                || (outgoing && cflag.as_i64().is_some_and(|f| f & FORWARDED_CLIENT_FLAG != 0))
        });
        Message {
            event_id: id.as_i64().unwrap_or(0),
            time: ts_local(ts),
            ts: ts.clone(),
            chat_id: chat_id.clone(),
            chat: chat_id.as_i64().and_then(|i| chat_names.get(&i)).cloned().unwrap_or_default(),
            outgoing,
            sender: if outgoing { "me".to_string() } else { self.contact_name(contact_id) },
            sender_phone,
            text: text(&kind, body, &info),
            kind,
            token: token.clone(),
            reply_to: from_quote("token"),
            reply_text: from_quote("text"),
            file_name: fi.get("FileName").cloned().unwrap_or(Value::from("")),
            file_size: fi.get("FileSize").cloned().unwrap_or(Value::Null),
            file_md5: md5_hex(fi.get("FileHash")),
            payload_path: path_or_empty(payload),
            thumbnail_path: path_or_empty(thumb),
            edit_of: info.get("edit").and_then(|e| e.get("token")).cloned(),
            edited: false,
            forwarded,
            deleted: None,
            local_path: None,
        }
    }
}

/// The kind of a message by its event type and code: text, photo, ... reaction, typeN, unknown.
fn kind(etype: &Value, mtype: &Value) -> String {
    if etype.as_i64() == Some(EVENT_REACTION) {
        return "reaction".to_string();
    }
    mtype.as_i64().and_then(message_type).map_or_else(
        || if mtype.is_null() { "unknown".into() } else { format!("type{}", plain(mtype)) },
        str::to_string,
    )
}

/// The text of a message of a kind: the body, the shared contact, the URL of a link without text.
fn text(kind: &str, body: &Value, info: &Map<String, Value>) -> Value {
    let body = if truthy(body) { plain(body) } else { String::new() };
    let get = |k: &str| info.get(k).cloned().unwrap_or(Value::from(""));
    match kind {
        "contact" => Value::from(format!("{} {}", plain(&get("Name")), plain(&get("PhoneNumber"))).trim().to_string()),
        "reaction" => Value::from(format!("reaction to message {body}")),
        "deleted" | "service" | "voice" | "call" => Value::from(""),
        "link" if body.is_empty() => get("URL"),
        _ => Value::from(body),
    }
}

/// The marks "deleted in Viber" of the history of a backup copy; none in other databases.
pub(super) fn deletion_marks(con: &Connection) -> Result<HashMap<i64, (i64, String)>> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn md5_hex_of_file_hash() {
        assert_eq!(md5_hex(Some(&json!("AAECAwQFBgcICQoLDA0ODw=="))), "000102030405060708090a0b0c0d0e0f");
        for bad in [json!("not base64!"), json!("AAE"), json!(null), json!(""), json!(5)] {
            assert_eq!(md5_hex(Some(&bad)), "");
        }
    }
}
