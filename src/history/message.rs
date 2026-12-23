//! Messages: the query, the record of a message as JSON, edits and marks of a backup copy.

use std::collections::{HashMap, HashSet};

use base64::Engine;
use rusqlite::Connection;
use serde_json::{Map, Value};

use super::Data;
use super::time::ts_local;
use crate::base::error::Result;
use crate::base::hash::hex;
use crate::base::json::{plain, truthy};
use crate::base::sqlite;
use crate::viber::codes::{EVENT_REACTION, message_type};
use crate::viber::sql::{self, NOT_A_SHOWN_EDIT};

/// fileInfo.FileHash (base64 of md5) as hex; "" when it is absent or malformed.
pub fn md5_hex(file_hash: Option<&Value>) -> String {
    match file_hash.and_then(Value::as_str).filter(|s| !s.is_empty()) {
        Some(s) => base64::engine::general_purpose::STANDARD.decode(s).map(|b| hex(&b)).unwrap_or_default(),
        None => String::new(),
    }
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

impl Data {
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
            sql::messages(self.layout, q.reactions.then_some(self.self_id)),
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
            let cols: Vec<Value> =
                (0..sql::MESSAGE_COLUMNS).map(|i| r.get_ref(i).map(sqlite::json)).collect::<rusqlite::Result<_>>()?;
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
        let mut st = self.con.prepare(&sql::edited(self.layout))?;
        let set = st.query_map([], |r| r.get::<_, i64>(0))?.collect::<rusqlite::Result<HashSet<i64>>>()?;
        Ok(self.edited.get_or_init(|| set))
    }

    /// Columns: EventID, TimeStamp, Direction, etype, ChatID, ContactID, Token, mtype, Body, Info,
    /// PayloadPath, ThumbnailPath.
    #[expect(clippy::too_many_lines, reason = "R6: history/mod.rs is cut into files and the record gets a type (R7)")]
    pub(super) fn message(&self, c: &[Value], chat_names: &HashMap<i64, String>) -> Message {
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

/// A string field of a message ("" when absent or not a string).
pub fn field<'a>(m: &'a Message, k: &str) -> &'a str {
    m.get(k).and_then(Value::as_str).unwrap_or("")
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
