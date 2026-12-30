//! `backup DIR --follow` (spec 018): the copy kept up to date until stopped. Every few seconds a look at
//! the live files of the accounts (a stat of two files each, as `watch` does); after a change the copy is
//! updated as by `backup DIR`, at most once per `--every` and at the latest `--every` after the change, so
//! a message that stayed in Viber that long is in the copy before it can be deleted (FR-002). An update
//! is the run of `backup DIR` as it is: it holds the lock of the copy and commits by one rename, so a stop
//! in the middle leaves the previous copy (FR-003, FR-004). The first Ctrl+C or SIGTERM asks to stop: the
//! update in progress ends, the changes not yet in the copy are written, then the process exits.

use std::path::PathBuf;
use std::thread::sleep;
use std::time::{Duration, Instant};

use super::backup::{Params, print, update};
use super::{Ctx, Status};
use crate::base::error::{Result, fail};
use crate::base::interrupt;
use crate::base::paths::{self, abspath};
use crate::out::Sink;
use crate::store::live::State;

/// The least seconds between two updates unless `--every` or the config says otherwise.
const DEFAULT_EVERY: u64 = 60;
/// The pause between two looks at the live files (shorter when `--every` is).
const LOOK: Duration = Duration::from_secs(2);
/// How often the loop looks whether it was asked to stop or its reader went away.
const STEP: Duration = Duration::from_millis(200);

/// The notes said once, not at every update: of the chat filter (a name that names no chat, spec 021 FR-007), of a
/// schema viberdb does not know, of files that cannot be read.
const ONCE: [&str; 3] = [": backup filter: ", "newer than this viberdb knows", "files that cannot be read"];

/// `--every`: 1-3600 seconds.
fn every(secs: u64) -> Result<Duration> {
    if !(1..=3600).contains(&secs) {
        return fail("--every must be between 1 and 3600 seconds");
    }
    Ok(Duration::from_secs(secs))
}

/// The databases of the accounts, read from `config.db` again only when it changed.
#[derive(Default)]
struct Accounts {
    config: Option<State>,
    dbs: Vec<PathBuf>,
}

impl Accounts {
    /// The state of the live files of every account with a database; empty while the profile is not there.
    fn states(&mut self, ctx: &Ctx) -> Vec<State> {
        let Ok(prof) = ctx.profile() else { return Vec::new() };
        let config = State::of(&prof.path.join("config.db"));
        if self.config.as_ref() != Some(&config) {
            let Ok(accs) = prof.accounts() else { return Vec::new() };
            self.dbs = accs.into_iter().filter(|a| a.has_db).map(|a| a.db).collect();
            self.config = Some(config);
        }
        self.dbs.iter().map(|db| State::of(db)).collect()
    }
}

/// When the next update is due: the files changed since the last one (or there was none), and `every`
/// has passed since it.
struct Pace {
    every: Duration,
    /// the files as the last update saw them before it started
    seen: Option<Vec<State>>,
    last: Option<Instant>,
}

impl Pace {
    fn changed(&self, now: &[State]) -> bool {
        self.seen.as_deref() != Some(now)
    }

    fn due(&self, now: &[State], at: Instant) -> bool {
        self.changed(now) && self.last.is_none_or(|t| at.duration_since(t) >= self.every)
    }
}

/// The copy `backup --follow` keeps (the web interface of the service serves it, spec 022).
pub fn follow_dir(p: &Params) -> Result<PathBuf> {
    settings(p).map(|(dir, _)| dir)
}

/// The copy and the pace: DIR and `--every`, else `[backup]` of config.toml (spec 018 FR-006).
fn settings(p: &Params) -> Result<(PathBuf, Duration)> {
    let config = crate::base::config::strict()?;
    let dir = match (&p.dir, &config.backup_dir) {
        (Some(d), _) => paths::expand_user(d),
        (None, Some(d)) => d.clone(),
        (None, None) => {
            return fail(format!("backup --follow needs DIR ({} has no [backup] dir)", config.path.display()));
        }
    };
    Ok((abspath(dir), every(p.every.or(config.backup_every).unwrap_or(DEFAULT_EVERY))?))
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let (dir, every) = settings(p)?;
    let dir = dir.as_path();
    let look = LOOK.min(every);
    if p.log.is_some() {
        crate::base::platform::detach_console();
    }
    interrupt::gentle_stop();
    sink.note(&format!(
        "viberdb: keeping the backup in {} up to date (at most every {} s); Ctrl+C stops",
        dir.display(),
        every.as_secs()
    ));
    sink.flush()?;
    let mut pace = Pace { every, seen: None, last: None };
    let mut accounts = Accounts::default();
    let mut failing = false;
    let mut said = std::collections::HashSet::new();
    let mut next_look = Instant::now();
    loop {
        let stop = interrupt::stop_asked();
        if sink.closed() {
            return Ok(Status::Ok);
        }
        let now = Instant::now();
        if now < next_look && !stop {
            sleep(STEP.min(next_look - now));
            continue;
        }
        next_look = now + look;
        let files = accounts.states(ctx);
        // on a stop: the changes not yet in the copy are written first (unless the copy cannot be updated)
        if (pace.due(&files, now) || (stop && pace.changed(&files) && !failing)) && !files.is_empty() {
            pace.last = Some(now);
            match update(ctx, p, dir) {
                Ok(mut outcome) => {
                    outcome.notes.retain(|n| !ONCE.iter().any(|what| n.contains(what)) || said.insert(n.clone()));
                    // an earlier cache answered: the change is still to come, the next turn looks again
                    pace.seen = (!outcome.lagging).then_some(files);
                    if failing {
                        sink.note("viberdb: the backup is updated again");
                    }
                    failing = false;
                    print(&outcome, sink, |r| r["bytes"].as_i64().is_some_and(|b| b > 0))?;
                }
                Err(e) => {
                    if !failing {
                        sink.note(&format!("viberdb: {e} (trying again)"));
                    }
                    failing = true;
                }
            }
            sink.flush()?;
        }
        if stop {
            sink.note("viberdb: stopped");
            return Ok(Status::Ok);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(len: u64) -> State {
        State { db: Some(crate::store::live::Stamp { len, mtime_ns: 1 }), wal: None }
    }

    #[test]
    fn an_update_is_due_after_a_change_and_the_interval() {
        let t0 = Instant::now();
        let mut pace = Pace { every: Duration::from_secs(60), seen: None, last: None };
        assert!(pace.due(&[state(1)], t0), "the first look updates at once");
        (pace.seen, pace.last) = (Some(vec![state(1)]), Some(t0));
        assert!(!pace.due(&[state(1)], t0 + Duration::from_secs(600)), "no change, no update");
        assert!(!pace.due(&[state(2)], t0 + Duration::from_secs(59)), "a change waits for the interval");
        assert!(pace.due(&[state(2)], t0 + Duration::from_secs(60)));
        assert!(pace.due(&[state(1), state(1)], t0 + Duration::from_secs(60)), "a new account is a change");
    }

    #[test]
    fn every_limits() {
        assert_eq!(every(60).unwrap(), Duration::from_secs(60));
        for bad in [0, 3601] {
            assert!(every(bad).is_err(), "{bad}");
        }
    }
}
