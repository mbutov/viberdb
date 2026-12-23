//! Following the history: the cursor, what was recorded after it.

use std::collections::HashMap;

use serde_json::Value;

use super::Data;
use super::message::{Message, field};
use super::time::parse_time;
use crate::base::error::{Error, Result};
use crate::base::sqlite;
use crate::viber::schema::Generation;
use crate::viber::sql;

/// A position in the history of an account: the last event seen, (29.x, where reactions have a table
/// of their own) the last reaction, and the last record of the deletion journal of the cache
/// (journal.rs). All three only grow (AUTOINCREMENT), so a cursor stays valid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cursor {
    pub event: i64,
    pub reaction: i64,
    pub deletion: i64,
}

impl Cursor {
    /// "EVENT.REACTION.DELETION": three non-negative integers.
    pub fn parse(s: &str) -> Option<Cursor> {
        let num = |x: &str| (!x.is_empty() && x.chars().all(|c| c.is_ascii_digit())).then(|| x.parse().ok()).flatten();
        let mut parts = s.split('.');
        let c = Cursor { event: num(parts.next()?)?, reaction: num(parts.next()?)?, deletion: num(parts.next()?)? };
        parts.next().is_none().then_some(c)
    }

    /// Each part the larger of the two.
    pub fn max(self, other: Cursor) -> Cursor {
        Cursor {
            event: self.event.max(other.event),
            reaction: self.reaction.max(other.reaction),
            deletion: self.deletion.max(other.deletion),
        }
    }
}

impl std::fmt::Display for Cursor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.event, self.reaction, self.deletion)
    }
}

impl Data {
    // --- following the history (watch, events) -------------------------------------------
    /// The current end of the history: the last event and (29.x) the last reaction; the deletion part is
    /// that of the journal, not of the database (0 here).
    pub fn cursor(&self) -> Result<Cursor> {
        let max = |sql: &str| -> Result<i64> {
            Ok(self.con.query_row(sql, [], |r| r.get::<_, Option<i64>>(0))?.unwrap_or(0))
        };
        let reaction = if self.layout.reactions_table { max(sql::LAST_REACTION_ID)? } else { 0 };
        Ok(Cursor { event: max(sql::LAST_EVENT_ID)?, reaction, deletion: 0 })
    }

    /// What was recorded after `after`, in the order it was recorded, each with the cursor after it:
    /// messages, edits (with `edit_of`) and, with `reactions`, reactions.
    pub fn after(&self, after: Cursor, chat_ids: Option<&[i64]>, reactions: bool) -> Result<Vec<(Cursor, Message)>> {
        let chats = match chat_ids.filter(|ids| !ids.is_empty()) {
            Some(ids) => format!(" and e.ChatID in ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")),
            None => String::new(),
        };
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let rows = |src: String, from: i64| -> Result<Vec<(i64, Message)>> {
            let sql = format!("select * from {src} e where e.EventID > ?{chats} order by e.EventID");
            let mut st = self.con.prepare(&sql)?;
            let mut rows = st.query([from])?;
            let mut out = Vec::new();
            while let Some(r) = rows.next()? {
                let cols: Vec<Value> = (0..sql::MESSAGE_COLUMNS)
                    .map(|i| r.get_ref(i).map(sqlite::json))
                    .collect::<rusqlite::Result<_>>()?;
                let mut m = self.message(&cols, &names);
                // new: changed later only by an edit of its own; an edit carries the new text
                let is_edit = m.contains_key("edit_of");
                m.insert("edited".into(), Value::Bool(is_edit));
                out.push((cols[0].as_i64().unwrap_or(0), m));
            }
            Ok(out)
        };
        let ts = |m: &Message| m.get("ts").and_then(Value::as_i64).unwrap_or(0);
        if self.layout.generation == Generation::V27 {
            // 27.x: reactions are events too, one sequence
            let all = rows(sql::messages(self.layout, reactions.then_some(self.self_id)), after.event)?;
            return Ok(all.into_iter().map(|(id, m)| (Cursor { event: id, ..after }, m)).collect());
        }
        let msgs = rows(sql::messages(self.layout, None), after.event)?;
        let reacts = if reactions && self.layout.reactions_table {
            rows(sql::reactions(self.self_id), after.reaction)?
        } else {
            Vec::new()
        };
        // two sequences, each in the order of its ids, merged by time: the cursor of an item covers
        // everything before it in both
        let (mut i, mut j, mut at) = (0, 0, after);
        let mut out = Vec::with_capacity(msgs.len() + reacts.len());
        while i < msgs.len() || j < reacts.len() {
            let take_msg = j >= reacts.len() || (i < msgs.len() && ts(&msgs[i].1) <= ts(&reacts[j].1));
            if take_msg {
                at.event = msgs[i].0;
                out.push((at, msgs[i].1.clone()));
                i += 1;
            } else {
                at.reaction = reacts[j].0;
                out.push((at, reacts[j].1.clone()));
                j += 1;
            }
        }
        Ok(out)
    }

    /// The messages with these EventIDs (not reactions), by id: `watch` reports a call record that Viber
    /// changed as an `edited` event with its current content.
    pub fn by_event_ids(&self, ids: &[i64]) -> Result<HashMap<i64, Message>> {
        let mut out = HashMap::new();
        if ids.is_empty() {
            return Ok(out);
        }
        let names: HashMap<i64, String> = self.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let list = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let query = format!("select * from {} e where e.EventID in ({list})", sql::messages(self.layout, None));
        let mut st = self.con.prepare(&query)?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let cols: Vec<Value> =
                (0..sql::MESSAGE_COLUMNS).map(|i| r.get_ref(i).map(sqlite::json)).collect::<rusqlite::Result<_>>()?;
            out.insert(cols[0].as_i64().unwrap_or(0), self.message(&cols, &names));
        }
        Ok(out)
    }
}

/// The columns of event records in TSV (records of different kinds share one table).
pub const COLUMNS: &[&str] = &[
    "event",
    "cursor",
    "time",
    "ts",
    "chat_id",
    "chat",
    "outgoing",
    "sender",
    "sender_phone",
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
    "edit_of",
    "deleted_for",
];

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

/// What came after a cursor.
#[derive(Debug, Default)]
pub struct Batch {
    pub records: Vec<Message>,
    /// the cursor after the records: the end of the history, or (with a limit) the last record
    pub cursor: Cursor,
    /// for stderr: the cursor was ahead, deletions were dropped from the journal, the cache was rebuilt
    pub warnings: Vec<String>,
}

/// A part of the cursor above the current end (another account, a database restored from an older copy, a
/// lost journal) is taken as the end, with a warning.
pub fn not_ahead(from: Cursor, end: Cursor, warnings: &mut Vec<String>) -> Cursor {
    let mut ahead = Vec::new();
    for (name, f, e) in [
        ("event", from.event, end.event),
        ("reaction", from.reaction, end.reaction),
        ("deletion", from.deletion, end.deletion),
    ] {
        if f > e {
            ahead.push(format!("{name} {f} > {e}"));
        }
    }
    if ahead.is_empty() {
        return from;
    }
    warnings.push(format!(
        "the cursor is ahead of the history ({}): another account or an older database; going on from the \
         current end",
        ahead.join(", ")
    ));
    Cursor {
        event: from.event.min(end.event),
        reaction: from.reaction.min(end.reaction),
        deletion: from.deletion.min(end.deletion),
    }
}

/// A record of the journal as an event: a deletion, or a call record that changed.
pub struct Noticed {
    pub pos: i64,
    pub noticed: i64,
    pub event: &'static str,
    pub record: Message,
}

/// Messages (with the cursor after each) and records of the journal after `from`, each sequence in its own
/// order, merged by time, at most `limit`, with `event` and `cursor` in front; the cursor after them: the
/// last one taken, or `end` when everything was taken (events of chats not followed are not looked at
/// again).
pub fn merge(
    msgs: &[(Cursor, Message)],
    dels: &[Noticed],
    (from, end): (Cursor, Cursor),
    limit: Option<usize>,
) -> (Vec<Message>, Cursor) {
    let ts = |m: &Message| m.get("ts").and_then(Value::as_i64).unwrap_or(0);
    let (mut i, mut j, mut at) = (0, 0, from);
    let mut records = Vec::new();
    while (i < msgs.len() || j < dels.len()) && limit.is_none_or(|n| records.len() < n) {
        if j >= dels.len() || (i < msgs.len() && ts(&msgs[i].1) <= dels[j].noticed) {
            let (c, m) = &msgs[i];
            (at.event, at.reaction) = (c.event, c.reaction);
            records.push(record(kind(m), at, m.clone()));
            i += 1;
        } else {
            at.deletion = dels[j].pos;
            records.push(record(dels[j].event, at, dels[j].record.clone()));
            j += 1;
        }
    }
    let cursor = if i < msgs.len() || j < dels.len() { at } else { end.max(from) };
    (records, cursor)
}

/// `m` with `event` and `cursor` in front.
pub fn record(event: &str, cursor: Cursor, m: Message) -> Message {
    let mut r = Message::new();
    r.insert("event".into(), Value::from(event));
    r.insert("cursor".into(), Value::from(cursor.to_string()));
    r.extend(m);
    r
}

/// A cursor that does not parse, explained.
pub fn bad_cursor(s: &str) -> Error {
    Error::Msg(format!("bad cursor '{s}': a cursor is EVENT.REACTION.DELETION, three numbers from events or watch"))
}

/// `--after` and `--since`: a cursor of this version or an error.
pub fn parse_cursor(s: &str) -> Result<Cursor> {
    Cursor::parse(s).ok_or_else(|| bad_cursor(s))
}

/// `--since`: a cursor, an age (30s, 10m, 2h, 1d) or a local time.
#[derive(Debug, PartialEq)]
pub enum Since {
    Cursor(Cursor),
    /// epoch ms
    Time(i64),
}

pub fn parse_since(s: &str, now_ms: i64) -> Result<Since> {
    // digits and dots are a cursor, of this version or not
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return parse_cursor(s).map(Since::Cursor);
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
    parse_time(s).map(Since::Time)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursors() {
        let c = |event, reaction, deletion| Cursor { event, reaction, deletion };
        assert_eq!(Cursor::parse("12.3.4"), Some(c(12, 3, 4)));
        assert_eq!(Cursor::parse("0.0.0"), Some(c(0, 0, 0)));
        for bad in ["12.3", "12", "12.3.", "1.2.3.4", "1h", "-1.0.0", "a.b.c", ""] {
            assert_eq!(Cursor::parse(bad), None, "{bad}");
        }
        assert_eq!(c(5, 7, 9).to_string(), "5.7.9");
        let err = parse_cursor("5.7").unwrap_err().to_string();
        assert_eq!(err, "bad cursor '5.7': a cursor is EVENT.REACTION.DELETION, three numbers from events or watch");
    }

    #[test]
    fn since_forms() {
        let now = 1_000_000_000;
        assert_eq!(parse_since("10m", now).unwrap(), Since::Time(now - 600_000));
        assert_eq!(parse_since("2h", now).unwrap(), Since::Time(now - 7_200_000));
        assert_eq!(
            parse_since("141146.1908.3", now).unwrap(),
            Since::Cursor(Cursor { event: 141146, reaction: 1908, deletion: 3 })
        );
        assert!(parse_since("141146.1908", now).unwrap_err().to_string().starts_with("bad cursor"));
        assert!(matches!(parse_since("2026-12-22 12:00", now).unwrap(), Since::Time(_)));
        assert!(parse_since("soon", now).is_err());
    }

    #[test]
    fn a_cursor_ahead_is_the_end() {
        let mut w = Vec::new();
        let end = Cursor { event: 10, reaction: 5, deletion: 3 };
        assert_eq!(not_ahead(Cursor { event: 9, reaction: 5, deletion: 0 }, end, &mut w).event, 9);
        assert!(w.is_empty());
        let c = not_ahead(Cursor { event: 12, reaction: 1, deletion: 7 }, end, &mut w);
        assert_eq!(c, Cursor { event: 10, reaction: 1, deletion: 3 });
        assert_eq!(w.len(), 1);
        assert!(w[0].contains("event 12 > 10, deletion 7 > 3"), "{}", w[0]);
    }
}
