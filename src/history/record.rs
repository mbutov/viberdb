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

/// Whether the owner deleted the message (spec 020 FR-001): it was lost on this side (`me`), or it is the owner's own
/// one deleted for everyone; someone else's message deleted for everyone is not the owner's deletion.
pub fn deleted_by_owner(scope: &str, outgoing: bool) -> bool {
    scope == "me" || (scope == "everyone" && outgoing)
}

/// What a call record tells (spec 009 FR-002, FR-006): the source codes, the duration and the outcome read from
/// them; `media` stays null until a code tells audio from video.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// `audio`, `video`; None while no code tells them apart
    pub media: Option<&'static str>,
    /// `connected`, `not_connected`, `answered_elsewhere`
    pub outcome: &'static str,
    pub call_type: Value,
    pub call_status: Value,
    /// seconds, null when not recorded
    pub duration: Value,
}

/// The status of a call answered on another device of the account (spec 009 FR-006).
const ANSWERED_ELSEWHERE: i64 = 9;
/// The status of a call that did not take place on this device: no answer, declined, cancelled.
const NOT_CONNECTED: i64 = 6;

impl Call {
    /// A call by its codes and duration (FR-006, FR-007): status 9 answered elsewhere, 6 not connected, any
    /// other by the duration.
    pub fn new(call_type: Value, call_status: Value, duration: Value) -> Call {
        let outcome = match call_status.as_i64() {
            Some(ANSWERED_ELSEWHERE) => "answered_elsewhere",
            Some(NOT_CONNECTED) => "not_connected",
            _ if duration.as_i64().is_some_and(|d| d > 0) => "connected",
            _ => "not_connected",
        };
        Call { media: None, outcome, call_type, call_status, duration }
    }

    pub const COLUMNS: [&str; 5] = ["call_media", "call_outcome", "call_type", "call_status", "duration"];

    /// The fields of a call in a record, in their order (`COLUMNS`).
    pub fn insert_into(&self, m: &mut Map<String, Value>) {
        m.insert("call_media".into(), self.media.map_or(Value::Null, Value::from));
        m.insert("call_outcome".into(), Value::from(self.outcome));
        m.insert("call_type".into(), self.call_type.clone());
        m.insert("call_status".into(), self.call_status.clone());
        m.insert("duration".into(), self.duration.clone());
    }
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
    /// a call (type `call`, spec 009)
    pub call: Option<Call>,
    /// the contact of the sender: the owner's for an own message, None when the history does not name one
    pub sender_id: Option<i64>,
    /// a link message: the URL and the title of its preview (`Info.URL`, `Title`; not in the record, spec 010)
    pub link: Option<(String, Value)>,
}

impl Message {
    /// The columns of messages in TSV, whatever fields a message has: those of every one, then those of some.
    pub fn columns(own: &[&'static str]) -> Vec<&'static str> {
        let every = [
            "time",
            "ts",
            "chat_id",
            "chat",
            "outgoing",
            "sender",
            "sender_phone",
            "sender_id",
            "type",
            "text",
            "token",
            "reply_to",
            "reply_text",
            "file_name",
            "file_size",
            "file_md5",
            "payload_path",
            "thumbnail_path",
            "edited",
            "forwarded",
        ];
        [&every, own, &["edit_of"], &Call::COLUMNS, &DELETED_COLUMNS].concat()
    }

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
        m.insert("sender_id".into(), self.sender_id.map_or(Value::Null, Value::from));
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
        if let Some(c) = &self.call {
            c.insert_into(&mut m);
        }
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

    /// Whether the message is marked as deleted by the owner.
    pub fn deleted_by_owner(&self) -> bool {
        self.deleted.as_ref().is_some_and(|d| deleted_by_owner(&d.scope, self.outgoing))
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

/// The fields of a message deleted in Viber that a backup copy kept.
pub const DELETED_COLUMNS: [&str; 2] = ["deleted_in_viber", "deleted_for"];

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
