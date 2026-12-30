//! `watch`: follow a running Viber, one event record per line until stopped.

use std::thread::sleep;

use clap::Args;

use super::follow::{self, Deletions};
use super::{Ctx, Status, chat_ids, render};
use crate::base::error::Result;
use crate::history::{Batch, Body, Event, Follow, Since};
use crate::history::{Cursor, Data, Query};
use crate::out::{Row, Sink};
use crate::store::cache::Sync;
use crate::store::decrypt::{Session, lag_warning};
use crate::store::journal::Journal;
use crate::store::live;
use crate::store::profile::Account;

#[derive(Args)]
pub struct Params {
    /// only this chat (id, name, part of the name or phone of a direct chat); repeat for several
    #[arg(long, value_name = "CHAT")]
    pub chat: Vec<String>,
    /// include reactions (likes)
    #[arg(long)]
    pub reactions: bool,
    /// first print what came after a cursor, or since an age (30s, 10m, 2h, 1d) or a local time
    #[arg(long, value_name = "CURSOR|AGE|TIME")]
    pub since: Option<String>,
    /// seconds between two looks at viber.db, 0.2-60 (a look is a stat of two files)
    #[arg(long, value_name = "SECONDS", default_value_t = 2.0)]
    pub interval: f64,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let pause = follow::interval(p.interval)?;
    let since = p
        .since
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| crate::history::parse_since(s, chrono::Utc::now().timestamp_millis()))
        .transpose()?;
    let prof = ctx.profile()?;
    let acc = ctx.account(&prof)?;
    let session = Session::new(&crate::store::cache::default_dir(), &prof, &acc, ctx.key()?)?;
    if session.cache.load_meta().is_none() {
        sink.note("viberdb: building the cache of the account (once)");
    }
    sink.columns(crate::history::COLUMNS);
    let mut seen = live::State::of(&acc.db);
    let report = session.sync(ctx.source.refresh)?;
    if report.sync == Sync::Stale {
        sink.note(&lag_warning(&report));
        // the files are looked at again, also when they do not change any more
        seen = live::State::default();
    }
    // each look syncs the cache first and only then opens it and the journal; neither stays open across
    // a sync (a rebuilt cache is a new file, and a sync must not drop the POSIX locks of a reader)
    let (ids, cursor) = {
        let data = Data::open(&session.cache.db, Some(&acc.id))?.with_phones(ctx.source.phones);
        let journal = Journal::open(&session.cache.deleted)?;
        let ids = chat_ids(&data, &p.chat)?;
        let f = Follow { chat_ids: ids.as_deref(), reactions: p.reactions };
        let cursor = start(&data, Deletions::Journal(journal.as_ref()), &f, since.as_ref(), sink)?;
        (ids, cursor)
    };
    sink.flush()?;
    sink.note(&format!("viberdb: watching from cursor {cursor}; Ctrl+C stops"));
    let f = Follow { chat_ids: ids.as_deref(), reactions: p.reactions };
    let looking = Looking { session: &session, acc: &acc, f: &f, pause, phones: ctx.source.phones };
    looking.run(seen, cursor, sink)
}

/// What came since `--since`; the cursor to follow from.
fn start(
    data: &Data,
    deletions: Deletions<'_>,
    f: &Follow<'_>,
    since: Option<&Since>,
    sink: &mut dyn Sink,
) -> Result<Cursor> {
    let cursor = follow::end(data, deletions, Cursor::default())?;
    match since {
        None => Ok(cursor),
        Some(Since::Cursor(c)) => {
            let batch = follow::after(data, deletions, *c, f, None)?;
            print_batch(sink, &batch)?;
            Ok(batch.cursor)
        }
        Some(Since::Time(t)) => {
            let q = Query { chat_ids: f.chat_ids, since: Some(*t), reactions: f.reactions, ..Default::default() };
            data.messages(&q, |m| {
                let e = Event { event: crate::history::kind(&m), cursor, body: Body::Message(Box::new(m)) };
                sink.record(&Row { json: e.json(), text: render::event(&e) })
            })?;
            Ok(cursor)
        }
    }
}

/// The loop of `watch`: a look at the files every interval, a sync and the events after a change.
struct Looking<'a> {
    session: &'a Session,
    acc: &'a Account,
    f: &'a Follow<'a>,
    pause: std::time::Duration,
    phones: bool,
}

impl Looking<'_> {
    fn run(&self, mut seen: live::State, mut cursor: Cursor, sink: &mut dyn Sink) -> Result<Status> {
        let mut lag = follow::Lag::default();
        let mut failing = false;
        loop {
            sleep(self.pause);
            if sink.closed() {
                return Ok(Status::Ok);
            }
            follow::check_cache_dir(&self.session.cache)?;
            let now = live::State::of(&self.acc.db);
            if now == seen {
                continue;
            }
            let (report, batch) = match self.look(cursor) {
                Ok(r) => r,
                Err(e) => {
                    if !failing {
                        sink.note(&format!("viberdb: {e} (trying again)"));
                    }
                    failing = true;
                    continue;
                }
            };
            failing = false;
            // a stale answer is consistent but old: the files are looked at again after the interval
            if let Some(w) = lag.update(&report) {
                sink.note(&format!("viberdb: {w}"));
            }
            if report.sync != Sync::Stale {
                seen = now;
            }
            print_batch(sink, &batch)?;
            cursor = batch.cursor;
            sink.flush()?;
        }
    }

    /// A sync, then what came after the cursor (the cache and the journal closed again).
    fn look(&self, cursor: Cursor) -> Result<(crate::store::cache::SyncReport, Batch)> {
        let report = self.session.sync(false)?;
        let data = Data::open(&self.session.cache.db, Some(&self.acc.id))?.with_phones(self.phones);
        let journal = Journal::open(&self.session.cache.deleted)?;
        let batch = follow::after(&data, Deletions::Journal(journal.as_ref()), cursor, self.f, None)?;
        Ok((report, batch))
    }
}

/// The warnings and records of a batch of `watch`.
fn print_batch(sink: &mut dyn Sink, batch: &Batch) -> Result<()> {
    for w in &batch.warnings {
        sink.note(&format!("viberdb: {w}"));
    }
    for r in &batch.records {
        sink.record(&Row { json: r.json(), text: render::event(r) })?;
    }
    Ok(())
}
