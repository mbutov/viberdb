//! The records of `attachments`: a file of a message (where it is, where it was copied) and a file of the
//! downloads folders no message refers to (FR-013).

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value};

use super::State;
use crate::base::json::{plain, truthy};
use crate::base::paths::show;
use crate::cmd::render::chars;
use crate::history::{DELETED_COLUMNS, Message, ts_local};
use crate::out::Record;

/// The record of a file of a message: where it is, where it was copied.
pub(super) struct Attachment<'a> {
    pub(super) m: &'a Message,
    pub(super) path: &'a str,
    pub(super) status: State,
    pub(super) copied: &'a str,
}

/// The size of a file on disk, if it is there.
pub(super) fn disk_size(path: &str) -> Option<u64> {
    (!path.is_empty()).then(|| fs::metadata(path).ok().map(|m| m.len())).flatten()
}

/// The columns of the files in TSV.
pub(super) fn columns() -> Vec<&'static str> {
    let every = [
        "time",
        "sender",
        "type",
        "file_name",
        "status",
        "path",
        "copied_to",
        "token",
        "chat_id",
        "chat",
        "file_size",
        "disk_size",
        "forwarded",
    ];
    [&every[..], &DELETED_COLUMNS].concat()
}

impl Record for Attachment<'_> {
    fn json(&self) -> Map<String, Value> {
        let m = self.m;
        let mut d = Map::new();
        d.insert("time".into(), Value::from(m.time.clone()));
        d.insert("sender".into(), Value::from(m.sender.clone()));
        d.insert("type".into(), Value::from(m.kind.clone()));
        d.insert("file_name".into(), m.file_name.clone());
        d.insert("status".into(), Value::from(self.status.as_str()));
        d.insert("path".into(), Value::from(self.path));
        d.insert("copied_to".into(), Value::from(self.copied));
        d.insert("token".into(), m.token.clone());
        // spec 010: the fields added after those of before
        d.insert("chat_id".into(), m.chat_id.clone());
        d.insert("chat".into(), Value::from(m.chat.clone()));
        d.insert("file_size".into(), m.file_bytes().map_or(Value::Null, Value::from));
        d.insert("disk_size".into(), disk_size(self.path).map_or(Value::Null, Value::from));
        d.insert("forwarded".into(), m.forwarded.map_or(Value::Null, Value::Bool));
        if let Some(del) = &m.deleted {
            d.insert("deleted_in_viber".into(), Value::from(del.noticed.clone()));
            d.insert("deleted_for".into(), Value::from(del.scope.clone()));
        }
        d
    }

    fn text(&self) -> String {
        let m = self.m;
        let what = if truthy(&m.file_name) { plain(&m.file_name) } else { m.kind.clone() };
        format!(
            "{}  {:10}  {:20}  {what}  {}",
            m.time,
            self.status.as_str(),
            chars(&m.sender, 20),
            if self.copied.is_empty() { self.path } else { self.copied }
        )
    }
}

/// The record of a file of the downloads folders no message refers to.
pub(super) struct Orphan<'a> {
    pub(super) path: &'a Path,
}

impl Record for Orphan<'_> {
    fn json(&self) -> Map<String, Value> {
        let meta = fs::metadata(self.path).ok();
        let mtime = meta.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        let ts = mtime.map(|d| i64::try_from(d.as_millis()).unwrap_or(0));
        let mut d = Map::new();
        d.insert("time".into(), Value::from(ts.map_or_else(String::new, |t| ts_local(&Value::from(t)))));
        d.insert("sender".into(), Value::from(""));
        d.insert("type".into(), Value::from("orphan"));
        d.insert("file_name".into(), Value::from(self.path.file_name().map(|n| n.to_string_lossy().into_owned())));
        d.insert("status".into(), Value::from(State::Orphan.as_str()));
        d.insert("path".into(), Value::from(show(self.path)));
        d.insert("copied_to".into(), Value::from(""));
        d.insert("token".into(), Value::Null);
        d.insert("chat_id".into(), Value::Null);
        d.insert("chat".into(), Value::from(""));
        d.insert("file_size".into(), Value::Null);
        d.insert("disk_size".into(), meta.map_or(Value::Null, |m| Value::from(m.len())));
        d.insert("forwarded".into(), Value::Null);
        d
    }

    fn text(&self) -> String {
        format!("{:16}  {:10}  {:20}  {}", "", "orphan", "", show(self.path))
    }
}
