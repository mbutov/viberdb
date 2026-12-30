//! `events --after CURSOR`: what Viber recorded after a cursor, then the new cursor; `--wait` for the first.

use std::time::{Duration, Instant};

use clap::Args;
use serde_json::{Map, Value};

use super::follow::{self, Deletions};
use super::{Ctx, Status, chat_ids, render};
use crate::base::error::Result;
use crate::history::{Batch, Follow};
use crate::history::{Cursor, Data};
use crate::out::{Record, Row, Sink};
use crate::store::cache::Sync;
use crate::store::decrypt::{Session, lag_warning};
use crate::store::journal::Journal;
use crate::store::live;

#[derive(Args)]
pub struct Params {
    /// a cursor of an earlier `events` or `watch`; without it only the current cursor is printed
    #[arg(long, value_name = "CURSOR")]
    pub after: Option<String>,
    /// only this chat; repeat for several
    #[arg(long, value_name = "CHAT")]
    pub chat: Vec<String>,
    /// include reactions (likes)
    #[arg(long)]
    pub reactions: bool,
    /// at most N events; the cursor then points after the last one printed
    #[arg(long, value_name = "N")]
    pub limit: Option<usize>,
    /// when nothing came after the cursor, wait up to SECONDS (0-120) for the first event
    #[arg(long, value_name = "SECONDS", default_value_t = 0, value_parser = clap::value_parser!(u64).range(0..=120))]
    pub wait: u64,
    /// seconds between two looks at viber.db while waiting, 0.2-60
    #[arg(long, value_name = "SECONDS", default_value_t = 2.0)]
    pub interval: f64,
}

/// The last record of `events`: the cursor to pass next time.
struct CursorRecord(Cursor);

impl Record for CursorRecord {
    fn json(&self) -> Map<String, Value> {
        let mut c = Map::new();
        c.insert("event".into(), Value::from("cursor"));
        c.insert("cursor".into(), Value::from(self.0.to_string()));
        c
    }

    fn text(&self) -> String {
        format!("cursor {}", self.0)
    }
}

/// The batch after `from` (or only the end of the history).
fn batch(data: &Data, deletions: Deletions<'_>, from: Option<Cursor>, p: &Params) -> Result<Batch> {
    let ids = chat_ids(data, &p.chat)?;
    let f = Follow { chat_ids: ids.as_deref(), reactions: p.reactions };
    match from {
        None => Ok(Batch { cursor: follow::end(data, deletions, Cursor::default())?, ..Default::default() }),
        Some(c) => follow::after(data, deletions, c, &f, p.limit.filter(|&n| n > 0)),
    }
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let pause = follow::interval(p.interval)?;
    let from = p.after.as_deref().filter(|s| !s.is_empty()).map(crate::history::parse_cursor).transpose()?;
    if ctx.plain().is_some() {
        // a plain copy does not change: no waiting, no deletions (002 FR-004)
        let o = ctx.open(sink)?;
        return print(sink, &batch(&o.data, Deletions::Plain, from, p)?);
    }
    let prof = ctx.profile()?;
    let acc = ctx.account(&prof)?;
    let session = Session::new(&crate::store::cache::default_dir(), &prof, &acc, ctx.key()?)?;
    let deadline = Instant::now() + Duration::from_secs(p.wait);
    let mut refresh = ctx.source.refresh;
    loop {
        let mut seen = live::State::of(&acc.db);
        let report = session.sync(refresh)?;
        if report.sync == Sync::Stale {
            // an earlier cache answered: the files are looked at again, also when they do not change any more
            seen = live::State::default();
        }
        refresh = false;
        // read, then close the cache and the journal before the next sync
        let found = {
            let data = Data::open(&session.cache.db, Some(&acc.id))?.with_phones(ctx.source.phones);
            let journal = Journal::open(&session.cache.deleted)?;
            batch(&data, Deletions::Journal(journal.as_ref()), from, p)?
        };
        if from.is_none()
            || !found.records.is_empty()
            || !follow::changed(&acc.db, &seen, &follow::Wait { pause, deadline }, &session.cache, sink)?
        {
            if report.sync == Sync::Stale {
                sink.note(&lag_warning(&report));
            }
            return print(sink, &found);
        }
    }
}

/// The records of `events`, its warnings, and the cursor to pass next time: the last record (in tsv, where
/// rows have the columns of the header, on stderr).
fn print(sink: &mut dyn Sink, batch: &Batch) -> Result<Status> {
    for w in &batch.warnings {
        sink.note(&format!("viberdb: {w}"));
    }
    sink.columns(crate::history::COLUMNS);
    for r in &batch.records {
        sink.record(&Row { json: r.json(), text: render::event(r) })?;
    }
    sink.trailer(&CursorRecord(batch.cursor))?;
    Ok(Status::Ok)
}
