//! The records of the history: a message (or reaction), a deletion noticed by the cache, an event of
//! `watch`/`events`. Fields the way Viber stores them (`ts`, `token`, `file_size`, ...) stay JSON values, so
//! the output does not change in a byte; the names and the order of the fields are written once, in `json()`.

use serde_json::{Map, Value};

use super::follow::Cursor;
use crate::base::json::truthy;

/// A mark "deleted in Viber" of a message of a backup copy (spec 002 FR-023).
#[derive(Clone, Debug, PartialEq)]
pub struct Deletion {
    /// when it was noticed, local time
    pub noticed: String,
    /// `everyone` or `me`
    pub scope: String,
}

/// One message or reaction, the record of `messages` and `search`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub event_id: i64,
    /// local time of `ts`
    pub time: String,
    pub ts: Value,
    pub chat_id: Value,
    pub chat: String,
    pub outgoing: bool,
    pub sender: String,
    /// None when it is hidden (spec 005 FR-019)
    pub sender_phone: Option<String>,
    /// text, photo, ... reaction, typeN, unknown (`type` in the record)
    pub kind: String,
    pub text: Value,
    pub token: Value,
    pub reply_to: Value,
    pub reply_text: Value,
    pub file_name: Value,
    pub file_size: Value,
    pub file_md5: String,
    pub payload_path: Value,
    pub thumbnail_path: Value,
    /// an edit (shown when its original is not in the history, and by watch): the token it changes
    pub edit_of: Option<Value>,
    pub edited: bool,
    /// a mark of a forward (spec 005 FR-020); None for a message whose content Viber erased
    pub forwarded: Option<bool>,
    pub deleted: Option<Deletion>,
    /// `messages --files`: where the file is on disk ("" when it is not)
    pub local_path: Option<String>,
}

impl Message {
    /// The fields in their stable order (constitution V).
    pub fn json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("time".into(), Value::from(self.time.clone()));
        m.insert("ts".into(), self.ts.clone());
        m.insert("chat_id".into(), self.chat_id.clone());
        m.insert("chat".into(), Value::from(self.chat.clone()));
        m.insert("outgoing".into(), Value::Bool(self.outgoing));
        m.insert("sender".into(), Value::from(self.sender.clone()));
        m.insert("sender_phone".into(), self.sender_phone.clone().map_or(Value::Null, Value::from));
        m.insert("type".into(), Value::from(self.kind.clone()));
        m.insert("text".into(), self.text.clone());
        m.insert("token".into(), self.token.clone());
        m.insert("reply_to".into(), self.reply_to.clone());
        m.insert("reply_text".into(), self.reply_text.clone());
        m.insert("file_name".into(), self.file_name.clone());
        m.insert("file_size".into(), self.file_size.clone());
        m.insert("file_md5".into(), Value::from(self.file_md5.clone()));
        m.insert("payload_path".into(), self.payload_path.clone());
        m.insert("thumbnail_path".into(), self.thumbnail_path.clone());
        if let Some(t) = &self.edit_of {
            m.insert("edit_of".into(), t.clone());
        }
        m.insert("edited".into(), Value::Bool(self.edited));
        m.insert("forwarded".into(), self.forwarded.map_or(Value::Null, Value::Bool));
        if let Some(d) = &self.deleted {
            m.insert("deleted_in_viber".into(), Value::from(d.noticed.clone()));
            m.insert("deleted_for".into(), Value::from(d.scope.clone()));
        }
        if let Some(p) = &self.local_path {
            m.insert("local_path".into(), Value::from(p.clone()));
        }
        m
    }

    /// The time as epoch ms (0 when it is not a number).
    pub fn ts_ms(&self) -> i64 {
        self.ts.as_i64().unwrap_or(0)
    }

    pub fn has_file(&self) -> bool {
        [&self.payload_path, &self.file_name, &self.thumbnail_path].into_iter().any(truthy)
    }

    /// The size of the file (fileInfo.FileSize, a number or a string), if known.
    pub fn file_bytes(&self) -> Option<u64> {
        match &self.file_size {
            Value::Number(n) => n.as_u64(),
            Value::String(s) => s.parse().ok(),
            _ => None,
        }
    }

    /// The token of the message a reaction is for (its text is "reaction to message <token>").
    pub fn reaction_to(&self) -> Option<i64> {
        if self.kind != "reaction" {
            return None;
        }
        text_of(&self.text).rsplit(' ').next()?.parse().ok()
    }

    /// The key of a message in a backup copy: its token, or `c<chat>-<time>` for a message without one.
    pub fn key(&self) -> String {
        match self.token.as_i64().filter(|&t| t != 0) {
            Some(t) => t.to_string(),
            None => format!("c{}-{}", self.chat_id.as_i64().unwrap_or(0), self.ts_ms()),
        }
    }
}

/// A string value, "" for any other.
pub fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// A deletion the cache noticed: when, the chat, the token; no text.
#[derive(Clone, Debug, PartialEq)]
pub struct Deleted {
    pub time: String,
    pub ts: i64,
    pub chat_id: Option<i64>,
    pub chat: String,
    pub token: Value,
    /// `everyone` or `me`
    pub deleted_for: String,
}

impl Deleted {
    pub fn json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("time".into(), Value::from(self.time.clone()));
        m.insert("ts".into(), Value::from(self.ts));
        m.insert("chat_id".into(), self.chat_id.map_or(Value::Null, Value::from));
        m.insert("chat".into(), Value::from(self.chat.clone()));
        m.insert("type".into(), Value::from("deleted"));
        m.insert("token".into(), self.token.clone());
        m.insert("deleted_for".into(), Value::from(self.deleted_for.clone()));
        m
    }
}

/// What an event is about.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Message(Box<Message>),
    Deleted(Deleted),
}

/// An event of `watch` and `events`: `message`, `edited`, `reaction` or `deleted`, with the cursor after it.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub event: &'static str,
    pub cursor: Cursor,
    pub body: Body,
}

impl Event {
    /// `event` and `cursor` in front of the fields of the message or the deletion.
    pub fn json(&self) -> Map<String, Value> {
        let mut r = Map::new();
        r.insert("event".into(), Value::from(self.event));
        r.insert("cursor".into(), Value::from(self.cursor.to_string()));
        r.extend(match &self.body {
            Body::Message(m) => m.json(),
            Body::Deleted(d) => d.json(),
        });
        r
    }
}
