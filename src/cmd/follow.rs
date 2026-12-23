//! Following the history (spec 013): `watch` prints what Viber records while it runs, `events` prints what
//! came after a cursor and exits (or, with `--wait`, waits for it). Both read only the cache of the account
//! and its deletion journal, synced and written by whichever viberdb noticed a change first (cache.rs,
//! deletions.rs, journal.rs); nothing of the history is kept in memory between two looks. Each keeps its
//! own cursor: the last EventID, ReactionID and position in the deletion journal.
//!
//! What Viber records (checked with Viber 29 on Windows and Linux, see docs/en/schema.md):
//! * a message, incoming or outgoing, is a new row in Events (EventID only grows);
//! * an edit is a new row whose Info.edit.token names the edited message, which changes in place;
//! * a reaction (29.x) is a new row in Reactions (in 27.x an Events row of type 3);
//! * deleting for everyone turns the row into code 72 without text, deleting for oneself removes it.

use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::base::error::{Error, Result, fail};
use crate::history::{Cursor, Data, Message, field, ts_local};
use crate::store::cache::{Cache, Sync, SyncReport};
use crate::store::journal::{Entry, Journal};
use crate::store::live::State;

/// A stale cache (the previous one answered) for longer than this is reported once (FR-005).
const LAG_WARNING: Duration = Duration::from_secs(30);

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

/// Where the deletions come from.
#[derive(Clone, Copy)]
pub enum Deletions<'a> {
    /// the journal of the cache (None: there is none yet, or it was removed)
    Journal(Option<&'a Journal>),
    /// a --plain copy has no journal: the deletion part of a cursor stays as it is
    Plain,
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

/// Runs `f` with the cache and the journal each in one read transaction: a sync by another process
/// between two queries would otherwise make the cursor miss or repeat events.
fn snapshot<T>(data: &Data, deletions: Deletions<'_>, f: impl FnOnce() -> Result<T>) -> Result<T> {
    crate::base::sqlite::snapshot(&data.con, || match deletions {
        Deletions::Journal(Some(j)) => j.snapshot(f),
        _ => f(),
    })
}

/// The current end of the history and of the deletion journal; `from` gives the deletion part of a plain
/// copy.
pub fn end(data: &Data, deletions: Deletions<'_>, from: Cursor) -> Result<Cursor> {
    snapshot(data, deletions, || end_in(data, deletions, from))
}

fn end_in(data: &Data, deletions: Deletions<'_>, from: Cursor) -> Result<Cursor> {
    let mut c = data.cursor()?;
    c.deletion = match deletions {
        Deletions::Journal(Some(j)) => j.last()?,
        Deletions::Journal(None) => 0,
        Deletions::Plain => from.deletion,
    };
    Ok(c)
}

/// The records after `from` with `event` and `cursor` in front, at most `limit`: messages, edits,
/// reactions (with `f.reactions`) and deletions, each sequence in its own order, merged by time; the
/// cursor of a record covers everything before it.
pub fn after(
    data: &Data,
    deletions: Deletions<'_>,
    from: Cursor,
    f: &Follow<'_>,
    limit: Option<usize>,
) -> Result<Batch> {
    snapshot(data, deletions, || after_in(data, deletions, from, f, limit))
}

fn after_in(
    data: &Data,
    deletions: Deletions<'_>,
    from: Cursor,
    f: &Follow<'_>,
    limit: Option<usize>,
) -> Result<Batch> {
    let mut warnings = Vec::new();
    let end = end_in(data, deletions, from)?;
    let from = not_ahead(from, end, &mut warnings);
    let msgs = data.after(from, f.chat_ids, f.reactions)?;
    let dels = match deletions {
        Deletions::Journal(Some(j)) if from.deletion < end.deletion => {
            journal_records(data, j, from, f, &mut warnings)?
        }
        _ => Vec::new(),
    };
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
    // everything taken: the end, so that events of chats not followed are not looked at again
    let cursor = if i < msgs.len() || j < dels.len() { at } else { end.max(from) };
    Ok(Batch { records, cursor, warnings })
}

/// A part of the cursor above the current end (another account, a database restored from an older copy, a
/// lost journal) is taken as the end, with a warning.
fn not_ahead(from: Cursor, end: Cursor, warnings: &mut Vec<String>) -> Cursor {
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
struct Noticed {
    pos: i64,
    noticed: i64,
    event: &'static str,
    record: Message,
}

/// The records of the journal after the cursor that the follower may have seen: a message with an EventID
/// above the cursor came after it (one deleted for everyone is still there, as a `message` of type
/// `deleted`; a call record is there as it is now). Gaps and dropped records become warnings.
fn journal_records(
    data: &Data,
    j: &Journal,
    from: Cursor,
    f: &Follow<'_>,
    warnings: &mut Vec<String>,
) -> Result<Vec<Noticed>> {
    let (first, at) = j.first_kept()?;
    if from.deletion + 1 < first {
        let since = at.map_or_else(|| "now".to_string(), |t| ts_local(&Value::from(t)));
        warnings.push(format!(
            "deletions before {since} are no longer kept (30 days, {} records); earlier ones are missed",
            crate::store::journal::MAX_RECORDS
        ));
    }
    let mut entries = Vec::new();
    for e in j.after(from.deletion, f.chat_ids)? {
        if e.kind == "gap" {
            warnings.push(format!(
                "the cache was built anew at {}: deletions before it may be missed",
                ts_local(&Value::from(e.noticed))
            ));
        } else if e.event_id.is_none_or(|id| id <= from.event) {
            entries.push(e);
        }
    }
    let calls: Vec<i64> = entries.iter().filter(|e| e.kind == "call").filter_map(|e| e.event_id).collect();
    let mut calls = data.by_event_ids(&calls)?;
    let mut out = Vec::with_capacity(entries.len());
    for e in entries {
        let (event, record) = if e.kind == "call" {
            // as it is now; gone meanwhile: its deletion follows
            let Some(mut m) = e.event_id.and_then(|id| calls.remove(&id)) else { continue };
            m.insert("edited".into(), Value::Bool(true));
            m.insert("edit_of".into(), m["token"].clone());
            ("edited", m)
        } else {
            ("deleted", deleted(data, &e)?)
        };
        out.push(Noticed { pos: e.pos, noticed: e.noticed, event, record });
    }
    Ok(out)
}

/// `m` with `event` and `cursor` in front.
pub fn record(event: &str, cursor: Cursor, m: Message) -> Message {
    let mut r = Message::new();
    r.insert("event".into(), Value::from(event));
    r.insert("cursor".into(), Value::from(cursor.to_string()));
    r.extend(m);
    r
}

/// A deletion: when it was noticed, the chat, the token; no text.
fn deleted(data: &Data, e: &Entry) -> Result<Message> {
    let mut m = Message::new();
    m.insert("time".into(), Value::from(ts_local(&Value::from(e.noticed))));
    m.insert("ts".into(), Value::from(e.noticed));
    m.insert("chat_id".into(), e.chat_id.map_or(Value::Null, Value::from));
    m.insert("chat".into(), Value::from(e.chat_id.map(|c| data.chat_name(c)).transpose()?.unwrap_or_default()));
    m.insert("type".into(), Value::from("deleted"));
    m.insert("token".into(), e.token.clone());
    m.insert("deleted_for".into(), Value::from(e.kind.clone()));
    Ok(m)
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
    crate::history::parse_time(s).map(Since::Time)
}

/// `--interval`: the pause between two looks at viber.db, 0.2-60 s (FR-003).
pub fn interval(secs: f64) -> Result<Duration> {
    if !(0.2..=60.0).contains(&secs) {
        return fail("--interval must be between 0.2 and 60 seconds");
    }
    Ok(Duration::from_secs_f64(secs))
}

/// `events --wait`: how long to wait for the first event, and how often to look.
#[derive(Clone, Copy)]
pub struct Wait {
    pub secs: u64,
    pub interval: f64,
}

/// Waits until the live files are no longer in the state `seen` (true) or `deadline` passes (false),
/// looking every `pause`.
pub fn changed(db: &Path, seen: &State, pause: Duration, deadline: Instant, cache: &Cache) -> Result<bool> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(false);
        }
        sleep(pause.min(left));
        check_cache_dir(cache)?;
        if State::of(db) != *seen {
            return Ok(true);
        }
    }
}

/// The cache directory went away while following (`uninstall`): stop rather than build it again.
pub fn check_cache_dir(cache: &Cache) -> Result<()> {
    if cache.dir.is_dir() {
        return Ok(());
    }
    fail(format!("the cache {} was removed (uninstall?); stopping", cache.dir.display()))
}

/// How long the previous cache has been answering: one warning when it is longer than 30 s, one line when
/// it is over.
#[derive(Default)]
pub struct Lag {
    since: Option<Instant>,
    warned: bool,
}

impl Lag {
    pub fn update(&mut self, report: &SyncReport) -> Option<String> {
        self.update_at(report, Instant::now())
    }

    fn update_at(&mut self, report: &SyncReport, now: Instant) -> Option<String> {
        if report.sync != Sync::Stale {
            let was = self.warned;
            (self.since, self.warned) = (None, false);
            return was.then(|| "caught up".to_string());
        }
        let since = *self.since.get_or_insert(now);
        if self.warned || now.duration_since(since) <= LAG_WARNING {
            return None;
        }
        self.warned = true;
        Some(format!("{}; events lag behind (cache of {})", crate::store::decrypt::lag_reason(report), report.synced))
    }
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
    fn interval_limits() {
        assert_eq!(interval(2.0).unwrap(), Duration::from_secs(2));
        assert_eq!(interval(0.2).unwrap(), Duration::from_millis(200));
        assert!(interval(60.0).is_ok());
        for bad in [0.0, 0.1, 60.5, -1.0, f64::NAN] {
            assert!(interval(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_long_lag_is_reported_once() {
        let stale = SyncReport { lag: Some(crate::store::cache::Lag::KeptChanging), ..SyncReport::stale_for_tests() };
        let fresh = SyncReport { sync: Sync::Fresh, ..stale.clone() };
        let t0 = Instant::now();
        let mut lag = Lag::default();
        assert_eq!(lag.update_at(&stale, t0), None);
        assert_eq!(lag.update_at(&stale, t0 + Duration::from_secs(20)), None);
        let w = lag.update_at(&stale, t0 + Duration::from_secs(31)).unwrap();
        assert!(w.starts_with("Viber kept writing; events lag behind (cache of "), "{w}");
        assert_eq!(lag.update_at(&stale, t0 + Duration::from_secs(60)), None, "once");
        assert_eq!(lag.update_at(&fresh, t0 + Duration::from_secs(61)).as_deref(), Some("caught up"));
        assert_eq!(lag.update_at(&fresh, t0 + Duration::from_secs(62)), None);
        assert_eq!(lag.update_at(&stale, t0 + Duration::from_secs(70)), None, "a new lag starts over");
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
