//! Following the history (spec 013), shared by `watch` and `events`: `watch` prints what Viber records while it runs, `events` prints what
//! came after a cursor and exits (or, with `--wait`, waits for it). Both read only the cache of the account
//! and its deletion journal, synced and written by whichever viberdb noticed a change first (cache/,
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

use crate::base::error::{Result, fail};
use crate::history::{Batch, Body, Cursor, Data, Deleted, Follow, Noticed, merge, not_ahead, ts_local};
use crate::out::Sink;
use crate::store::cache::{Cache, Sync, SyncReport};
use crate::store::journal::{Entry, Journal};
use crate::store::live::State;

/// A stale cache (the previous one answered) for longer than this is reported once (FR-005).
const LAG_WARNING: Duration = Duration::from_secs(30);

/// Where the deletions come from.
#[derive(Clone, Copy)]
pub enum Deletions<'a> {
    /// the journal of the cache (None: there is none yet, or it was removed)
    Journal(Option<&'a Journal>),
    /// a --plain copy has no journal: the deletion part of a cursor stays as it is
    Plain,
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
    let (records, cursor) = merge(&msgs, &dels, (from, end), limit);
    Ok(Batch { records, cursor, warnings })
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
            m.edited = true;
            m.edit_of = Some(m.token.clone());
            ("edited", Body::Message(Box::new(m)))
        } else {
            ("deleted", Body::Deleted(deleted(data, &e)?))
        };
        out.push(Noticed { pos: e.pos, noticed: e.noticed, event, record });
    }
    Ok(out)
}

/// A deletion: when it was noticed, the chat, the token; no text.
fn deleted(data: &Data, e: &Entry) -> Result<Deleted> {
    Ok(Deleted {
        time: ts_local(&Value::from(e.noticed)),
        ts: e.noticed,
        chat_id: e.chat_id,
        chat: e.chat_id.map(|c| data.chat_name(c)).transpose()?.unwrap_or_default(),
        token: e.token.clone(),
        deleted_for: e.kind.clone(),
    })
}

/// `--interval`: the pause between two looks at viber.db, 0.2-60 s (FR-003).
pub fn interval(secs: f64) -> Result<Duration> {
    if !(0.2..=60.0).contains(&secs) {
        return fail("--interval must be between 0.2 and 60 seconds");
    }
    Ok(Duration::from_secs_f64(secs))
}

/// How `events --wait` waits: a look at the live files every `pause` until `deadline`.
pub struct Wait {
    pub pause: Duration,
    pub deadline: Instant,
}

/// How often a wait looks whether its reader is still there (a cancelled call of the MCP server).
const STEP: Duration = Duration::from_millis(100);

/// Waits until the live files are no longer in the state `seen` (true), or `deadline` passes or the reader
/// of `sink` goes away (false).
pub fn changed(db: &Path, seen: &State, wait: &Wait, cache: &Cache, sink: &dyn Sink) -> Result<bool> {
    let mut next = Instant::now() + wait.pause;
    loop {
        let now = Instant::now();
        if now >= wait.deadline || sink.closed() {
            return Ok(false);
        }
        sleep(STEP.min(wait.deadline - now).min(next.saturating_duration_since(now)));
        if Instant::now() < next {
            continue;
        }
        next += wait.pause;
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
}
