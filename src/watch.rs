//! Following the history: `watch` prints what Viber records while it runs, `events` prints what came
//! after a cursor and exits. Both read the decrypted copy in the cache, so several of them (agents,
//! sessions) cost one decryption per change of viber.db: the first one after the change makes the copy
//! under the account lock, the others take it. Each keeps its own cursor; nothing is shared but the
//! cache.
//!
//! What Viber records (checked with Viber 29 on Windows and Linux, see docs/en/schema.md):
//! * a message, incoming or outgoing, is a new row in Events (EventID only grows);
//! * an edit is a new row whose Info.edit.token names the edited message, which changes in place;
//! * a reaction (29.x) is a new row in Reactions (in 27.x an Events row of type 3);
//! * deleting for everyone turns the row into code 72 without text, deleting for oneself removes it.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;

use crate::data::{Cursor, Data, Message, Recent, field};
use crate::error::Result;

/// How many of the last messages are compared between two copies to notice deletions.
pub const DELETION_WINDOW: i64 = 5000;
/// Code of a message deleted for everyone.
const DELETED_FOR_EVERYONE: i64 = 72;

/// What to follow.
pub struct Follow<'a> {
    pub chat_ids: Option<&'a [i64]>,
    pub reactions: bool,
}

/// The kind of an event record.
pub fn kind(m: &Message) -> &'static str {
    if field(m, "type") == "reaction" {
        "reaction"
    } else if m.contains_key("edit_of") {
        "edited"
    } else {
        "message"
    }
}

/// The records after `from` with `event` and `cursor`, and the cursor after them: the end of the
/// history, so that events of chats not followed are not looked at again.
pub fn after(data: &Data, from: Cursor, f: &Follow<'_>) -> Result<(Vec<Message>, Cursor)> {
    let mut out = Vec::new();
    for (c, m) in data.after(from, f.chat_ids, f.reactions)? {
        out.push(record(kind(&m), c, m));
    }
    Ok((out, data.cursor()?.max(from)))
}

/// `m` with `event` and `cursor` in front.
pub fn record(event: &str, cursor: Cursor, m: Message) -> Message {
    let mut r = Message::new();
    r.insert("event".into(), Value::from(event));
    r.insert("cursor".into(), Value::from(cursor.to_string()));
    r.extend(m);
    r
}

/// Notices deletions by comparing the last messages of two copies.
#[derive(Default)]
pub struct Deletions {
    known: BTreeMap<i64, Recent>,
}

impl Deletions {
    /// Compares with the copy `data`, remembers it and returns the deletions as records.
    pub fn update(&mut self, data: &Data, f: &Follow<'_>, cursor: Cursor) -> Result<Vec<Message>> {
        let from = (cursor.event - DELETION_WINDOW).max(0);
        let now = data.recent(from, f.chat_ids)?;
        let mut out = Vec::new();
        for (id, old) in &self.known {
            if *id <= from || old.code == DELETED_FOR_EVERYONE {
                continue;
            }
            let scope = match now.get(id) {
                None => "me",
                Some(n) if n.code == DELETED_FOR_EVERYONE => "everyone",
                Some(_) => continue,
            };
            out.push(deleted(data, cursor, old, scope)?);
        }
        self.known = now;
        Ok(out)
    }
}

/// The record of a deleted message: what is known of it.
fn deleted(data: &Data, cursor: Cursor, r: &Recent, scope: &str) -> Result<Message> {
    let mut m = Message::new();
    m.insert("time".into(), Value::from(crate::data::ts_local(&Value::from(r.ts))));
    m.insert("ts".into(), Value::from(r.ts));
    m.insert("chat_id".into(), Value::from(r.chat_id));
    m.insert("chat".into(), Value::from(data.chat_name(r.chat_id)?));
    m.insert("type".into(), Value::from("deleted"));
    m.insert("token".into(), r.token.clone());
    m.insert("deleted_for".into(), Value::from(scope));
    Ok(record("deleted", cursor, m))
}

/// `--since`: a cursor, an age (30s, 10m, 2h, 1d) or a local time.
#[derive(Debug, PartialEq)]
pub enum Since {
    Cursor(Cursor),
    /// epoch ms
    Time(i64),
}

pub fn parse_since(s: &str, now_ms: i64) -> Result<Since> {
    if let Some(c) = Cursor::parse(s) {
        return Ok(Since::Cursor(c));
    }
    let unit = |u: char| match u {
        's' => Some(1),
        'm' => Some(60),
        'h' => Some(3600),
        'd' => Some(86400),
        _ => None,
    };
    if let Some(u) = s.chars().last().and_then(unit)
        && let Ok(n) = s[..s.len() - 1].parse::<i64>()
    {
        return Ok(Since::Time(now_ms - n * u * 1000));
    }
    crate::data::parse_time(s).map(Since::Time)
}

/// The pause between two looks at viber.db.
pub fn interval(secs: f64) -> Duration {
    Duration::from_millis((secs.max(0.2) * 1000.0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors() {
        assert_eq!(Cursor::parse("12.3"), Some(Cursor { event: 12, reaction: 3 }));
        assert_eq!(Cursor::parse("12"), Some(Cursor { event: 12, reaction: 0 }));
        assert_eq!(Cursor::parse("12."), None);
        assert_eq!(Cursor::parse("1h"), None);
        assert_eq!(Cursor { event: 5, reaction: 7 }.to_string(), "5.7");
    }

    #[test]
    fn since_forms() {
        let now = 1_000_000_000;
        assert_eq!(parse_since("10m", now).unwrap(), Since::Time(now - 600_000));
        assert_eq!(parse_since("2h", now).unwrap(), Since::Time(now - 7_200_000));
        assert_eq!(parse_since("141146.1908", now).unwrap(), Since::Cursor(Cursor { event: 141146, reaction: 1908 }));
        assert!(matches!(parse_since("2026-12-22 12:00", now).unwrap(), Since::Time(_)));
        assert!(parse_since("soon", now).is_err());
    }
}
