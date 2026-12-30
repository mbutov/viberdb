//! `calls`: the call log (spec 009): every call of the history with the other party, the direction, the
//! outcome and the duration, newest first; filters, the time of a call back, totals by contact, chat or period.

use std::collections::HashMap;

use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::render::chars;
use super::{Ctx, Status, time_arg};
use crate::base::error::{Result, fail};
use crate::history::{Author, Call, Chat, DELETED_COLUMNS, Data, Message, Query, ts_local};
use crate::out::{Row, Sink};
use crate::viber::codes::TypeSet;

#[derive(Args)]
pub struct Params {
    /// only calls with this contact (id, name, part of the name, phone)
    #[arg(long, value_name = "CONTACT")]
    pub with: Option<String>,
    /// only calls in this chat (id, name, part of the name or phone of a direct chat)
    #[arg(long)]
    pub chat: Option<String>,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    #[arg(long, value_enum)]
    pub direction: Option<Direction>,
    /// audio or video: Viber does not store which, so nothing is shown (with a line on stderr)
    #[arg(long, value_enum)]
    pub media: Option<Media>,
    /// only calls of these outcomes, comma separated or repeated
    #[arg(long, value_enum, value_delimiter = ',')]
    pub outcome: Vec<Outcome>,
    /// only incoming calls without a conversation, here or on another device of the account
    #[arg(long)]
    pub missed: bool,
    /// only calls deleted in Viber (marked in a backup copy)
    #[arg(long)]
    pub deleted: bool,
    /// oldest first
    #[arg(long)]
    pub oldest: bool,
    /// at most N calls (or rows of --summary)
    #[arg(long)]
    pub limit: Option<usize>,
    /// a row per contact, chat or period (calls, incoming, outgoing, missed, duration) instead of the calls
    #[arg(long)]
    pub summary: bool,
    /// what --summary groups by
    #[arg(long, value_enum, value_name = "DIMENSION", default_value = "with", requires = "summary")]
    pub by: By,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Direction {
    Incoming,
    Outgoing,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Media {
    Audio,
    Video,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Outcome {
    Connected,
    #[value(name = "not_connected")]
    NotConnected,
    #[value(name = "answered_elsewhere")]
    AnsweredElsewhere,
}

impl Outcome {
    fn as_str(self) -> &'static str {
        match self {
            Outcome::Connected => "connected",
            Outcome::NotConnected => "not_connected",
            Outcome::AnsweredElsewhere => "answered_elsewhere",
        }
    }
}

/// The dimension of `--summary`.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum By {
    With,
    Chat,
    Month,
    Year,
}

/// A call of the log: the message record and what the log adds to it.
struct Entry {
    m: Message,
    /// the other party: the other member of a direct chat, the caller of an incoming group call
    contact: Option<i64>,
    group: bool,
    /// a missed call: the time (ms) of the first outgoing call to the same contact after it
    called_back: Option<i64>,
}

impl Entry {
    fn outcome(&self) -> &'static str {
        self.m.call.as_ref().map_or("not_connected", |c| c.outcome)
    }

    fn missed(&self) -> bool {
        !self.m.outgoing && self.outcome() == "not_connected"
    }

    fn duration(&self) -> Option<i64> {
        self.m.call.as_ref().and_then(|c| c.duration.as_i64())
    }
}

/// `h:mm:ss` of a duration in seconds; "-" when it is not recorded.
fn hms(seconds: Option<i64>) -> String {
    seconds.map_or_else(|| "-".to_string(), |s| format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60))
}

/// Every call of the history (in `chat_ids`, of the period, deleted only with `deleted`), oldest first, with its
/// other party and, for a missed one, the call back.
/// A call back counts also when it came after the period, or was not deleted.
fn entries(data: &Data, asked: &Query<'_>) -> Result<Vec<Entry>> {
    let q = &Query { until: None, deleted: false, ..*asked };
    let chats: HashMap<i64, &Chat> = data.chats()?.iter().map(|c| (c.id, c)).collect();
    let mut out = Vec::new();
    data.messages(q, |m| {
        let chat = m.chat_id.as_i64().and_then(|id| chats.get(&id));
        let group = chat.is_some_and(|c| c.kind != "direct");
        // the other member of a direct chat; in a group (or without a chat) the caller of an incoming call
        let contact = match chat {
            Some(c) if !group => c.others.first().copied(),
            _ => (!m.outgoing).then_some(m.sender_id).flatten(),
        };
        out.push(Entry { m, contact, group, called_back: None });
        Ok(())
    })?;
    // a call back: the first outgoing call to the same person after a missed one (FR-004)
    for i in 0..out.len() {
        if !out[i].missed() {
            continue;
        }
        let (who, ts) = (out[i].contact, out[i].m.ts_ms());
        out[i].called_back = out[i + 1..]
            .iter()
            .find(|e| e.m.outgoing && who.is_some() && e.contact == who && e.m.ts_ms() > ts)
            .map(|e| e.m.ts_ms());
    }
    out.retain(|e| asked.until.is_none_or(|t| e.m.ts_ms() < t) && (!asked.deleted || e.m.deleted.is_some()));
    Ok(out)
}

fn record(data: &Data, e: &Entry) -> Row {
    let mut json = Map::new();
    let m = &e.m;
    let person = e.contact.and_then(|c| data.contact(c));
    json.insert("time".into(), Value::from(m.time.clone()));
    json.insert("ts".into(), m.ts.clone());
    json.insert("chat_id".into(), m.chat_id.clone());
    json.insert("chat".into(), Value::from(m.chat.clone()));
    json.insert("contact_id".into(), e.contact.map_or(Value::Null, Value::from));
    json.insert("contact".into(), Value::from(e.contact.map_or_else(String::new, |c| data.name_of(c))));
    let phone = person.and_then(|c| data.shown_phone(c)).unwrap_or_default();
    json.insert("phone".into(), Value::from(phone));
    json.insert("direction".into(), Value::from(if m.outgoing { "outgoing" } else { "incoming" }));
    if let Some(c) = &m.call {
        c.insert_into(&mut json);
    }
    json.insert("kind".into(), Value::from(if e.group { "group" } else { "direct" }));
    json.insert("token".into(), m.token.clone());
    json.insert("forwarded".into(), m.forwarded.map_or(Value::Null, Value::Bool));
    json.insert("called_back".into(), e.called_back.map_or(Value::Null, |t| Value::from(ts_local(&Value::from(t)))));
    if let Some(d) = &m.deleted {
        json.insert("deleted_in_viber".into(), Value::from(d.noticed.clone()));
        json.insert("deleted_for".into(), Value::from(d.scope.clone()));
    }
    let who = e.contact.map_or_else(|| m.chat.clone(), |c| data.name_of(c));
    let text = format!(
        "{}  {:8}  {:18}  {:>8}  {who}{}",
        chars(&m.time, 16),
        if m.outgoing { "outgoing" } else { "incoming" },
        e.outcome(),
        hms(e.duration()),
        e.called_back.map_or_else(String::new, |t| format!("  (called back {})", ts_local(&Value::from(t))))
    );
    Row { json, text }
}

/// Whether a call passes the filters of the log that the query does not apply.
fn wanted(p: &Params, with: Option<&[i64]>, e: &Entry) -> bool {
    p.direction.is_none_or(|d| (d == Direction::Outgoing) == e.m.outgoing)
        && (p.outcome.is_empty() || p.outcome.iter().any(|o| o.as_str() == e.outcome()))
        && (!p.missed || e.missed())
        && with.is_none_or(|ids| e.contact.is_some_and(|c| ids.contains(&c)))
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let data = &o.data;
    let with = match p.with.as_deref().filter(|w| !w.is_empty()).map(|w| data.resolve_author(w)).transpose()? {
        Some(Author::Me) => return fail("--with needs the other party of a call, not me"),
        Some(Author::Contacts(ids)) => Some(ids),
        None => None,
    };
    let chat = p.chat.as_deref().filter(|c| !c.is_empty()).map(|c| data.resolve_chat(c)).transpose()?;
    let ids = chat.map(|c| vec![c.id]);
    let mut types = TypeSet::default();
    types.add("call");
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        types: Some(&types),
        deleted: p.deleted,
        ..Default::default()
    };
    if p.media.is_some() {
        sink.note(
            "viberdb: Viber does not store whether a call was audio or video (call_media is null): no call shown",
        );
        return Ok(Status::Ok);
    }
    let mut list: Vec<Entry> = entries(data, &q)?.into_iter().filter(|e| wanted(p, with.as_deref(), e)).collect();
    if p.summary {
        return summary(data, &list, p, sink);
    }
    if !p.oldest {
        list.reverse();
    }
    sink.columns(
        &[
            &["time", "ts", "chat_id", "chat", "contact_id", "contact", "phone", "direction"][..],
            &Call::COLUMNS,
            &["kind", "token", "forwarded", "called_back"],
            &DELETED_COLUMNS,
        ]
        .concat(),
    );
    for e in list.iter().take(p.limit.filter(|&l| l > 0).unwrap_or(usize::MAX)) {
        sink.record(&record(data, e))?;
    }
    Ok(Status::Ok)
}

/// The totals of one row of `--summary`.
#[derive(Default)]
struct Total {
    calls: i64,
    incoming: i64,
    outgoing: i64,
    missed: i64,
    duration: i64,
    first: i64,
    last: i64,
}

/// The first fields of a row of `--summary` and its totals.
type Group = (Map<String, Value>, Total);

/// `--summary --by with|chat|month|year` (FR-005): a row per value; by contact or chat the most talk first, by
/// period the newest first.
fn summary(data: &Data, list: &[Entry], p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let mut totals: HashMap<String, Group> = HashMap::new();
    for e in list {
        let (key, head) = head(data, e, p.by);
        let (_, t) = totals.entry(key).or_insert_with(|| (head, Total { first: e.m.ts_ms(), ..Total::default() }));
        t.calls += 1;
        if e.m.outgoing {
            t.outgoing += 1;
        } else {
            t.incoming += 1;
        }
        t.missed += i64::from(e.missed());
        t.duration += e.duration().unwrap_or(0);
        t.first = t.first.min(e.m.ts_ms());
        t.last = t.last.max(e.m.ts_ms());
    }
    let mut rows: Vec<(String, Group)> = totals.into_iter().collect();
    match p.by {
        By::With | By::Chat => rows.sort_by(|a, b| {
            (b.1.1.duration, b.1.1.calls, b.1.1.last)
                .cmp(&(a.1.1.duration, a.1.1.calls, a.1.1.last))
                .then(a.0.cmp(&b.0))
        }),
        By::Month | By::Year => rows.sort_by(|a, b| b.0.cmp(&a.0)),
    }
    for (key, (mut json, t)) in rows.into_iter().take(p.limit.filter(|&l| l > 0).unwrap_or(usize::MAX)) {
        let (first, last) = (ts_local(&Value::from(t.first)), ts_local(&Value::from(t.last)));
        for (k, v) in [("calls", t.calls), ("incoming", t.incoming), ("outgoing", t.outgoing), ("missed", t.missed)] {
            json.insert(k.into(), Value::from(v));
        }
        json.insert("duration".into(), Value::from(t.duration));
        json.insert("first".into(), Value::from(first.clone()));
        json.insert("last".into(), Value::from(last.clone()));
        let name = match p.by {
            By::With => json.get("contact").and_then(Value::as_str).unwrap_or_default().to_string(),
            By::Chat => json.get("chat").and_then(Value::as_str).unwrap_or_default().to_string(),
            By::Month | By::Year => key.clone(),
        };
        let text = format!(
            "{:>5}  {:>5} in  {:>5} out  {:>5} missed  {:>9}  {:16}  {:16}  {name}",
            t.calls,
            t.incoming,
            t.outgoing,
            t.missed,
            hms(Some(t.duration)),
            chars(&first, 16),
            chars(&last, 16)
        );
        sink.record(&Row { json, text })?;
    }
    Ok(Status::Ok)
}

/// The key of a call in the dimension and the first fields of its row.
fn head(data: &Data, e: &Entry, by: By) -> (String, Map<String, Value>) {
    let mut h = Map::new();
    let key = match by {
        By::With => {
            let person = e.contact.and_then(|c| data.contact(c));
            h.insert("contact_id".into(), e.contact.map_or(Value::Null, Value::from));
            h.insert("contact".into(), Value::from(e.contact.map_or_else(String::new, |c| data.name_of(c))));
            h.insert("phone".into(), Value::from(person.and_then(|c| data.shown_phone(c)).unwrap_or_default()));
            e.contact.map_or_else(|| "-".to_string(), |c| c.to_string())
        }
        By::Chat => {
            h.insert("chat_id".into(), e.m.chat_id.clone());
            h.insert("chat".into(), Value::from(e.m.chat.clone()));
            h.insert("kind".into(), Value::from(if e.group { "group" } else { "direct" }));
            e.m.chat_id.to_string()
        }
        By::Month | By::Year => {
            let n = if by == By::Month { 7 } else { 4 };
            let period: String = e.m.time.chars().take(n).collect();
            h.insert(if by == By::Month { "month" } else { "year" }.into(), Value::from(period.clone()));
            period
        }
    };
    (key, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_for_a_human() {
        assert_eq!(hms(Some(0)), "0:00:00");
        assert_eq!(hms(Some(3725)), "1:02:05");
        assert_eq!(hms(None), "-");
    }
}
