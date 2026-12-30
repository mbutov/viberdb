//! `diff OLD [NEW]`: what changed in the history of one account from one source to another (spec 012): new
//! messages, edits with the previous text, deletions with the content the old source kept. A source is a
//! backup directory, a decrypted SQLite file or a profile; without NEW the live history.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::render::chars;
use super::{Ctx, Status, time_arg};
use crate::backup;
use crate::base::error::{Result, fail};
use crate::base::json::plain;
use crate::base::paths::{abspath, expand_user, show};
use crate::history::{Data, Deletion, Message, Query, parse_time, ts_local};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the old source: a backup directory, a decrypted SQLite file or a Viber profile (or its copy)
    pub old: String,
    /// the new source (default: the live history of --profile and --account)
    pub new: Option<String>,
    /// only this chat (id, name, part of the name or phone of a direct chat), in each source
    #[arg(long)]
    pub chat: Option<String>,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// also reactions that came or went
    #[arg(long)]
    pub reactions: bool,
    /// a row per chat or month with the counts of differences (and a total row) instead of the records
    #[arg(long)]
    pub summary: bool,
    /// what --summary groups by
    #[arg(long, value_enum, value_name = "DIMENSION", default_value = "chat", requires = "summary")]
    pub by: By,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum By {
    Chat,
    Month,
}

/// One side of the comparison.
struct Side {
    data: Data,
    /// the account
    account: String,
    /// the local time of its state (the last update of a copy, the sync of a cache), if known
    state: String,
    /// a backup history: its messages no profile showed (spec 004 FR-023)
    unseen: HashSet<i64>,
    /// what it is, for the messages of stderr
    label: String,
}

/// A source given by its path: a backup directory, a profile (it has `config.db`) or a plain SQLite file.
fn open_source(ctx: &Ctx, arg: &str) -> Result<Side> {
    let path = abspath(expand_user(arg));
    let account = ctx.source.account.as_deref().filter(|a| !a.is_empty());
    if backup::manifest::exists(&path) {
        let (db, entry) = backup::open(&path, account)?;
        let unseen = unseen(&db)?;
        return Ok(Side {
            data: Data::open(&db, Some(&entry.id))?.with_phones(ctx.source.phones),
            account: entry.id.clone(),
            state: entry.state.clone(),
            unseen,
            label: format!("the backup copy {}", show(&path)),
        });
    }
    if path.join("config.db").is_file() {
        let s = &ctx.source;
        let prof = crate::store::profile::Profile::new(
            Some(&path.to_string_lossy()),
            s.machine_id.as_deref(),
            s.user.as_deref(),
            None,
        )?;
        let acc = prof.account(account)?;
        let tag = {
            use md5::{Digest, Md5};
            crate::base::hash::hex(&Md5::digest(path.to_string_lossy().as_bytes()))
        };
        let cache_dir = crate::store::cache::default_dir().join("sources").join(&tag[..16]);
        let d = crate::store::decrypt::decrypt_in(&cache_dir, &prof, &acc, ctx.key()?, s.refresh)?;
        return Ok(Side {
            data: Data::open(&d.cache.db, Some(&acc.id))?.with_phones(s.phones),
            account: acc.id.clone(),
            state: d.report.synced.clone(),
            unseen: HashSet::new(),
            label: format!("the profile {}", show(&path)),
        });
    }
    if path.is_file() {
        let state = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| ts_local(&Value::from(i64::try_from(d.as_millis()).unwrap_or(0))))
            .unwrap_or_default();
        let unseen = unseen(&path).unwrap_or_default();
        return Ok(Side {
            data: Data::open(&path, account)?.with_phones(ctx.source.phones),
            account: account.unwrap_or_default().to_string(),
            state,
            unseen,
            label: format!("the file {}", show(&path)),
        });
    }
    fail(format!("{}: not a backup directory, a Viber profile or an SQLite file", path.display()))
}

/// The EventIDs of the messages of a backup history no profile showed (`ViberdbOrigin.Profile = 0`).
fn unseen(db: &Path) -> Result<HashSet<i64>> {
    let con = crate::base::sqlite::open_ro(db)?;
    if !crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Profile")? {
        return Ok(HashSet::new());
    }
    let mut st = con.prepare("select EventID from ViberdbOrigin where Profile = 0")?;
    let ids = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// The live history of the context (without NEW).
fn live(ctx: &Ctx, sink: &mut dyn Sink) -> Result<Side> {
    let r = ctx.ready(sink)?;
    let state = match &r.origin {
        super::ctx::Origin::Live(l) => l.decrypted.report.synced.clone(),
        _ => String::new(),
    };
    Ok(Side {
        data: Data::open(&r.db, r.owner.as_deref())?.with_phones(ctx.source.phones),
        account: r.owner.clone().unwrap_or_default(),
        state,
        unseen: HashSet::new(),
        label: "the live history".to_string(),
    })
}

/// How a message is the same in two sources (FR-003): by token; without one by chat, time, direction, author,
/// type and text.
fn key(m: &Message) -> String {
    match m.token.as_i64().filter(|t| *t != 0) {
        Some(t) => format!("t:{t}:{}", m.kind == "reaction"),
        None => format!(
            "p:{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}\u{1f}{}",
            m.chat,
            m.ts_ms(),
            m.outgoing,
            m.sender,
            m.kind,
            plain(&m.text)
        ),
    }
}

/// What counts as the content of a message (FR-004): text, type, file name, size and MD5.
fn content(m: &Message) -> (String, String, String, String, String) {
    (plain(&m.text), m.kind.clone(), plain(&m.file_name), plain(&m.file_size), m.file_md5.clone())
}

/// The messages of a side for the query: the chat resolved in it, the period, reactions.
fn messages(side: &Side, p: &Params) -> Result<Vec<Message>> {
    let chat = match p.chat.as_deref().filter(|c| !c.is_empty()) {
        Some(c) => match side.data.find_chat(c)? {
            Some(chat) => Some(vec![chat.id]),
            // a chat this source does not have (`run` looks that one of them has it): nothing of it here
            None => Some(Vec::new()),
        },
        None => None,
    };
    let q = Query {
        chat_ids: chat.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        reactions: p.reactions,
        ..Default::default()
    };
    let mut out = Vec::new();
    side.data.messages(&q, |m| {
        out.push(m);
        Ok(())
    })?;
    Ok(out)
}

/// A difference.
struct Diff {
    event: &'static str,
    m: Message,
    old_text: Option<String>,
}

/// The period of the new side (FR-005, FR-017): its oldest message, and the oldest one (not a pin) of each
/// community by name.
fn period(new: &Side) -> Result<(i64, HashMap<String, i64>)> {
    let communities: HashSet<i64> = new.data.chats()?.iter().filter(|c| c.kind == "community").map(|c| c.id).collect();
    let mut oldest = i64::MAX;
    let mut per_community: HashMap<String, i64> = HashMap::new();
    new.data.messages(&Query::default(), |m| {
        let ts = m.ts_ms();
        // a message Viber stored without a time says nothing about the period
        if ts <= 0 {
            return Ok(());
        }
        oldest = oldest.min(ts);
        if m.chat_id.as_i64().is_some_and(|c| communities.contains(&c)) && m.kind != "pin" {
            let e = per_community.entry(m.chat.clone()).or_insert(ts);
            *e = (*e).min(ts);
        }
        Ok(())
    })?;
    Ok((oldest, per_community))
}

/// The differences from `old` to `new`, in time order, and how many old messages are gone outside the period
/// of the new side (not deletions).
fn compare(old: &Side, new: &Side, p: &Params) -> Result<(Vec<Diff>, usize)> {
    let (theirs, mine) = (messages(old, p)?, messages(new, p)?);
    let before: HashMap<String, &Message> = theirs.iter().map(|m| (key(m), m)).collect();
    let after: HashSet<String> = mine.iter().map(key).collect();
    let noticed = if new.state.is_empty() {
        ts_local(&Value::from(chrono::Utc::now().timestamp_millis()))
    } else {
        new.state.clone()
    };
    let mut out = Vec::new();
    for m in &mine {
        match before.get(&key(m)) {
            None => out.push(Diff { event: "message", m: m.clone(), old_text: None }),
            Some(o) if o.deleted.is_some() => {}
            Some(o) => {
                if let Some(d) = &m.deleted {
                    // a mark of the new backup copy: the content the old source kept (FR-012)
                    let mut gone = (*o).clone();
                    gone.deleted = Some(d.clone());
                    out.push(Diff { event: "deleted", m: gone, old_text: None });
                } else if m.kind == "deleted" && o.kind != "deleted" {
                    let mut gone = (*o).clone();
                    gone.deleted = Some(Deletion { noticed: noticed.clone(), scope: "everyone".into() });
                    out.push(Diff { event: "deleted", m: gone, old_text: None });
                } else if content(m) != content(o) {
                    out.push(Diff { event: "edited", m: m.clone(), old_text: Some(plain(&o.text)) });
                }
            }
        }
    }
    let (oldest, communities) = period(new)?;
    let mut outside = 0;
    for o in &theirs {
        if after.contains(&key(o)) || o.deleted.is_some() {
            continue;
        }
        let cleaned = communities.get(&o.chat).is_some_and(|first| o.ts_ms() < *first);
        // what only added sources brought is not a deletion of the profile (FR-015)
        let unseen = old.unseen.contains(&o.event_id);
        if o.ts_ms() < oldest || cleaned || unseen {
            outside += 1;
            continue;
        }
        let mut gone = o.clone();
        gone.deleted = Some(Deletion { noticed: noticed.clone(), scope: "me".into() });
        out.push(Diff { event: "deleted", m: gone, old_text: None });
    }
    out.sort_by_key(|d| (d.m.ts_ms(), d.m.event_id));
    Ok((out, outside))
}

fn record(d: &Diff) -> Row {
    let mut json = Map::new();
    json.insert("event".into(), Value::from(d.event));
    json.extend(d.m.json());
    if let Some(t) = &d.old_text {
        json.insert("old_text".into(), Value::from(t.clone()));
    }
    let text = match &d.old_text {
        Some(old) => format!(
            "{}  edited   {}  {}: {}  ->  {}",
            d.m.time,
            d.m.chat,
            d.m.sender,
            chars(old, 200),
            chars(&plain(&d.m.text), 200)
        ),
        None => format!("{}  {:8} {}  {}: {}", d.m.time, d.event, d.m.chat, d.m.sender, chars(&plain(&d.m.text), 200)),
    };
    Row { json, text }
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let old = open_source(ctx, &p.old)?;
    let new = match p.new.as_deref() {
        Some(n) => open_source(ctx, n)?,
        None => live(ctx, sink)?,
    };
    if !old.account.is_empty()
        && !new.account.is_empty()
        && old.account.trim_start_matches('+') != new.account.trim_start_matches('+')
    {
        return fail(format!(
            "the sources are of different accounts: {} of {}, {} of {}; give --account",
            old.account, old.label, new.account, new.label
        ));
    }
    if let (Ok(a), Ok(b)) = (parse_time(&old.state), parse_time(&new.state))
        && a > b
    {
        sink.note(&format!(
            "viberdb: {} ({}) is newer than {} ({}); compared in the given order",
            old.label, old.state, new.label, new.state
        ));
    }
    if let Some(c) = p.chat.as_deref().filter(|c| !c.is_empty())
        && old.data.find_chat(c)?.is_none()
    {
        new.data.resolve_chat(c)?;
    }
    let (diffs, outside) = compare(&old, &new, p)?;
    if outside > 0 {
        sink.note(&format!(
            "viberdb: {outside} messages of the old source are not in the new one but older than it (or brought by added \
             sources, or cleaned up by a community): not deletions"
        ));
    }
    if p.summary {
        return summary(&diffs, p.by, sink);
    }
    sink.columns(&[&["event"][..], &Message::columns(&[]), &["old_text"]].concat());
    for d in &diffs {
        sink.record(&record(d))?;
    }
    Ok(Status::Ok)
}

/// The counts of a row of `--summary` (FR-008).
#[derive(Default)]
struct Count {
    messages: u64,
    edited: u64,
    deleted: u64,
    everyone: u64,
    me: u64,
    first: Option<i64>,
    last: Option<i64>,
}

impl Count {
    fn add(&mut self, d: &Diff) {
        match d.event {
            "message" => self.messages += 1,
            "edited" => self.edited += 1,
            _ => {
                self.deleted += 1;
                if d.m.deleted.as_ref().is_some_and(|x| x.scope == "everyone") {
                    self.everyone += 1;
                } else {
                    self.me += 1;
                }
            }
        }
        let ts = d.m.ts_ms();
        self.first = Some(self.first.map_or(ts, |f| f.min(ts)));
        self.last = Some(self.last.map_or(ts, |l| l.max(ts)));
    }

    fn fields(&self, j: &mut Map<String, Value>) {
        let time = |t: Option<i64>| t.map_or(Value::from(""), |t| Value::from(ts_local(&Value::from(t))));
        for (k, v) in [("messages", self.messages), ("edited", self.edited), ("deleted", self.deleted)] {
            j.insert(k.into(), Value::from(v));
        }
        j.insert("deleted_everyone".into(), Value::from(self.everyone));
        j.insert("deleted_me".into(), Value::from(self.me));
        j.insert("first".into(), time(self.first));
        j.insert("last".into(), time(self.last));
    }
}

fn summary(diffs: &[Diff], by: By, sink: &mut dyn Sink) -> Result<Status> {
    let mut rows: BTreeMap<String, (Map<String, Value>, Count)> = BTreeMap::new();
    let mut total = Count::default();
    for d in diffs {
        let (key, head) = match by {
            By::Chat => {
                let mut h = Map::new();
                h.insert("chat_id".into(), d.m.chat_id.clone());
                h.insert("chat".into(), Value::from(d.m.chat.clone()));
                (d.m.chat.clone(), h)
            }
            By::Month => {
                let month: String = d.m.time.chars().take(7).collect();
                let mut h = Map::new();
                h.insert("period".into(), Value::from(month.clone()));
                (month, h)
            }
        };
        rows.entry(key).or_insert_with(|| (head, Count::default())).1.add(d);
        total.add(d);
    }
    let dim = if by == By::Chat { "chat" } else { "period" };
    for (key, (mut json, c)) in rows {
        c.fields(&mut json);
        json.insert("row".into(), Value::from("group"));
        sink.record(&Row { text: summary_text(&c, &key), json })?;
    }
    let mut json = Map::new();
    json.insert(dim.into(), Value::Null);
    total.fields(&mut json);
    json.insert("row".into(), Value::from("total"));
    sink.record(&Row { text: summary_text(&total, "total"), json })?;
    Ok(Status::Ok)
}

fn summary_text(c: &Count, label: &str) -> String {
    format!(
        "{:>6} new  {:>6} edited  {:>6} deleted ({} for everyone, {} for me)  {label}",
        c.messages, c.edited, c.deleted, c.everyone, c.me
    )
}
