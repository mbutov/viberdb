//! `stats`: how many messages, by chat, author, type, period, hour or day of week (spec 007); without `--by`
//! one summary record. No text, file name or link is printed (FR-012).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};
use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::chats::Kind;
use super::render::chars;
use super::{Ctx, Status, time_arg, type_set};
use crate::base::error::{Result, fail};
use crate::history::{Author, Chat, Data, Message, Query, ts_local};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// one or two dimensions, comma separated: chat, from, type, year, month, week, day, hour, weekday
    #[arg(long, value_enum, value_delimiter = ',', value_name = "DIMENSION[,DIMENSION]")]
    pub by: Vec<Dim>,
    /// only this chat (id, name, part of the name or phone of a direct chat)
    #[arg(long)]
    pub chat: Option<String>,
    /// only chats of this kind
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// only messages of this author: a contact (id, name, part of the name, phone) or me
    #[arg(long, value_name = "CONTACT|me")]
    pub from: Option<String>,
    /// only messages of these types (text, photo, file, ...), comma separated or repeated
    #[arg(long = "type", value_name = "TYPE", value_delimiter = ',')]
    pub types: Vec<String>,
    /// only messages deleted in Viber (type deleted, or marked in a backup copy)
    #[arg(long)]
    pub deleted: bool,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// the order of chat, author and type rows (periods, hours and days keep their time order)
    #[arg(long, value_enum, default_value = "messages")]
    pub sort: Sort,
    /// at most N rows (stderr says how many are not shown)
    #[arg(long)]
    pub limit: Option<usize>,
}

/// A dimension of `--by` (FR-002).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, ValueEnum)]
pub enum Dim {
    Chat,
    From,
    Type,
    Year,
    Month,
    Week,
    Day,
    Hour,
    Weekday,
}

impl Dim {
    /// Rows of a period, an hour or a day of week go in time order (FR-006).
    fn timely(self) -> bool {
        !matches!(self, Dim::Chat | Dim::From | Dim::Type)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Sort {
    Messages,
    Bytes,
    First,
    Last,
    Name,
}

/// The counts of a row (FR-003).
#[derive(Clone, Debug, Default)]
struct Count {
    messages: u64,
    incoming: u64,
    outgoing: u64,
    files: u64,
    bytes: u64,
    no_size: u64,
    first: Option<i64>,
    last: Option<i64>,
}

impl Count {
    fn add(&mut self, m: &Message) {
        let ts = m.ts_ms();
        self.messages += 1;
        if m.outgoing {
            self.outgoing += 1;
        } else {
            self.incoming += 1;
        }
        if m.has_file() {
            self.files += 1;
            match m.file_bytes() {
                Some(b) => self.bytes += b,
                None => self.no_size += 1,
            }
        }
        // a message Viber recorded without a time is counted, but it is not of 1970
        if ts <= 0 {
            return;
        }
        self.first = Some(self.first.map_or(ts, |f| f.min(ts)));
        self.last = Some(self.last.map_or(ts, |l| l.max(ts)));
    }

    /// The counts of `o` added.
    fn merge(&mut self, o: &Count) {
        for (mine, more) in
            [(&mut self.messages, o.messages), (&mut self.incoming, o.incoming), (&mut self.outgoing, o.outgoing)]
        {
            *mine += more;
        }
        self.files += o.files;
        self.bytes += o.bytes;
        self.no_size += o.no_size;
        self.first = [self.first, o.first].into_iter().flatten().min();
        self.last = self.last.max(o.last);
    }

    fn fields(&self, d: &mut Map<String, Value>) {
        let time = |t: Option<i64>| t.map_or(Value::from(""), |t| Value::from(ts_local(&Value::from(t))));
        for (k, v) in [("messages", self.messages), ("incoming", self.incoming), ("outgoing", self.outgoing)] {
            d.insert(k.into(), Value::from(v));
        }
        d.insert("first".into(), time(self.first));
        d.insert("last".into(), time(self.last));
        for (k, v) in [("files", self.files), ("bytes", self.bytes), ("unsized", self.no_size)] {
            d.insert(k.into(), Value::from(v));
        }
    }
}

/// A size for a human: B, KB, MB, GB (FR-013).
fn human(bytes: u64) -> String {
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i + 1 < units.len() {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 { format!("{bytes} B") } else { format!("{v:.1} {}", units[i]) }
}

const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The date of the local time of a message (`YYYY-MM-DD HH:MM:SS`).
fn date_of(time: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(time.get(..10)?, "%Y-%m-%d").ok()
}

/// The key of a message in a dimension: sortable in time order for periods, hours and days; the period of a message
/// without a time is empty.
fn key(m: &Message, dim: Dim) -> String {
    if m.ts_ms() <= 0 && matches!(dim, Dim::Year | Dim::Month | Dim::Week | Dim::Day) {
        return String::new();
    }
    let date = date_of(&m.time);
    match dim {
        Dim::Chat => m.chat_id.to_string(),
        Dim::From => {
            if m.outgoing {
                "me".to_string()
            } else {
                m.sender_id.map_or_else(String::new, |c| c.to_string())
            }
        }
        Dim::Type => m.kind.clone(),
        Dim::Year => m.time.chars().take(4).collect(),
        Dim::Month => m.time.chars().take(7).collect(),
        Dim::Day => m.time.chars().take(10).collect(),
        Dim::Week => date.map_or_else(String::new, week),
        Dim::Hour => m.time.get(11..13).unwrap_or("00").to_string(),
        Dim::Weekday => date.map_or_else(String::new, |d| d.weekday().number_from_monday().to_string()),
    }
}

/// The ISO week of a date: `2026-W33` (a week at the turn of the year belongs to its ISO year).
fn week(d: NaiveDate) -> String {
    let w = d.iso_week();
    format!("{}-W{:02}", w.year(), w.week())
}

/// The keys of a period dimension from `from` to `to` (dates), every one, for rows with zeros (FR-008).
fn periods(dim: Dim, from: NaiveDate, to: NaiveDate) -> Vec<String> {
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        let k = match dim {
            Dim::Year => format!("{}", d.year()),
            Dim::Month => format!("{}-{:02}", d.year(), d.month()),
            Dim::Week => week(d),
            _ => d.format("%Y-%m-%d").to_string(),
        };
        if out.last() != Some(&k) {
            out.push(k);
        }
        d += Duration::days(1);
        if out.len() > 100_000 {
            break;
        }
    }
    out
}

/// What a row shows of its dimensions (FR-004).
struct Names<'a> {
    data: &'a Data,
    chats: HashMap<i64, &'a Chat>,
}

impl Names<'_> {
    fn fields(&self, dim: Dim, key: &str, d: &mut Map<String, Value>) {
        match dim {
            Dim::Chat => {
                let id = key.parse::<i64>().ok();
                let chat = id.and_then(|i| self.chats.get(&i));
                d.insert("chat_id".into(), id.map_or(Value::Null, Value::from));
                d.insert("chat".into(), Value::from(chat.map(|c| c.name.clone()).unwrap_or_default()));
                d.insert("kind".into(), Value::from(chat.map_or("", |c| c.kind)));
            }
            Dim::From => {
                let id = key.parse::<i64>().ok();
                let person = id.and_then(|i| self.data.contact(i));
                d.insert("contact_id".into(), id.map_or(Value::Null, Value::from));
                let name =
                    if key == "me" { "me".to_string() } else { id.map_or_else(String::new, |i| self.data.name_of(i)) };
                d.insert("contact".into(), Value::from(name));
                d.insert(
                    "phone".into(),
                    Value::from(person.and_then(|c| self.data.shown_phone(c)).unwrap_or_default()),
                );
            }
            Dim::Type => {
                d.insert("type".into(), Value::from(key));
            }
            Dim::Hour => {
                d.insert("hour".into(), Value::from(key.parse::<u32>().unwrap_or(0)));
            }
            Dim::Weekday => {
                let n = key.parse::<usize>().unwrap_or(1);
                d.insert("weekday".into(), Value::from(n));
                d.insert("weekday_name".into(), Value::from(WEEKDAYS[n.clamp(1, 7) - 1]));
            }
            Dim::Year | Dim::Month | Dim::Week | Dim::Day => {
                d.insert("period".into(), Value::from(key));
            }
        }
    }

    /// The label of a key in the text.
    fn label(&self, dim: Dim, key: &str) -> String {
        let mut d = Map::new();
        self.fields(dim, key, &mut d);
        match dim {
            Dim::Chat => d["chat"].as_str().unwrap_or_default().to_string(),
            Dim::From => d["contact"].as_str().unwrap_or_default().to_string(),
            Dim::Weekday => d["weekday_name"].as_str().unwrap_or_default().to_string(),
            _ if key.is_empty() => "(no time)".to_string(),
            _ => key.to_string(),
        }
    }
}

/// `--chat` and `--kind`: the chats to count, None for all (as in `search`).
fn chats(data: &Data, p: &Params) -> Result<Option<Vec<i64>>> {
    let one = p.chat.as_deref().filter(|c| !c.is_empty()).map(|c| data.resolve_chat(c)).transpose()?;
    let Some(kind) = p.kind else { return Ok(one.map(|c| vec![c.id])) };
    let kind = kind.as_str();
    Ok(Some(match one {
        Some(c) => {
            if c.kind == kind {
                vec![c.id]
            } else {
                Vec::new()
            }
        }
        None => data.chats()?.iter().filter(|c| c.kind == kind).map(|c| c.id).collect(),
    }))
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    if p.by.len() > 2 {
        return fail("--by takes one or two dimensions");
    }
    let o = ctx.open(sink)?;
    let data = &o.data;
    let ids = chats(data, p)?;
    let from: Option<Author> =
        p.from.as_deref().filter(|f| !f.is_empty()).map(|f| data.resolve_author(f)).transpose()?;
    let types = type_set(&p.types)?;
    let (since, until) = (time_arg(p.since.as_deref())?, time_arg(p.until.as_deref())?);
    let q = Query {
        chat_ids: ids.as_deref(),
        since,
        until,
        from: from.as_ref(),
        types: types.as_ref(),
        deleted: p.deleted,
        ..Default::default()
    };
    let mut rows: BTreeMap<Vec<String>, Count> = BTreeMap::new();
    let mut all = Count::default();
    let (mut chat_set, mut authors) = (HashSet::new(), HashSet::new());
    data.messages(&q, |m| {
        all.add(&m);
        if let Some(c) = m.chat_id.as_i64() {
            chat_set.insert(c);
        }
        authors.insert(key(&m, Dim::From));
        if !p.by.is_empty() {
            rows.entry(p.by.iter().map(|d| key(&m, *d)).collect()).or_default().add(&m);
        }
        Ok(())
    })?;
    let names = Names { data, chats: data.chats()?.iter().map(|c| (c.id, c)).collect() };
    if p.by.is_empty() {
        return summary(&names, &all, (&chat_set, authors.len()), sink);
    }
    if p.by.len() == 1 {
        fill(&mut rows, p.by[0], &all, (since, until));
    }
    let mut list: Vec<(Vec<String>, Count)> = rows.into_iter().collect();
    order(&mut list, &p.by, p.sort, &names);
    let limit = p.limit.filter(|&l| l > 0).unwrap_or(usize::MAX);
    let hidden = list.len().saturating_sub(limit);
    for (keys, c) in list.into_iter().take(limit) {
        sink.record(&row(&names, &p.by, &keys, &c))?;
    }
    if hidden > 0 {
        sink.note(&format!("viberdb: {hidden} rows not shown (--limit)"));
    }
    Ok(Status::Ok)
}

/// Rows with zeros (FR-008): every hour and day of week, every period from the first to the last (or within
/// `--since`, `--until`).
fn fill(rows: &mut BTreeMap<Vec<String>, Count>, dim: Dim, all: &Count, (since, until): (Option<i64>, Option<i64>)) {
    let keys: Vec<String> = match dim {
        Dim::Hour => (0..24).map(|h| format!("{h:02}")).collect(),
        Dim::Weekday => (1..=7).map(|d| d.to_string()).collect(),
        Dim::Year | Dim::Month | Dim::Week | Dim::Day => {
            let date = |ms: Option<i64>| ms.and_then(|t| date_of(&ts_local(&Value::from(t))));
            let (from, to) = (date(since.or(all.first)), date(until.map(|u| u - 1).or(all.last)));
            match (from, to) {
                (Some(f), Some(t)) if all.messages > 0 => periods(dim, f, t),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    };
    for k in keys {
        rows.entry(vec![k]).or_default();
    }
}

/// Chat, author and type rows by `--sort` (most first; `name` by the name); periods, hours and days in time
/// order; with two dimensions the first decides, then the second.
fn order(list: &mut [(Vec<String>, Count)], dims: &[Dim], sort: Sort, names: &Names<'_>) {
    let cmp_dim = |i: usize, a: &(Vec<String>, Count), b: &(Vec<String>, Count)| {
        let dim = dims[i];
        if dim.timely() {
            return if dim == Dim::Hour || dim == Dim::Weekday {
                a.0[i].parse::<u32>().unwrap_or(0).cmp(&b.0[i].parse::<u32>().unwrap_or(0))
            } else {
                a.0[i].cmp(&b.0[i])
            };
        }
        std::cmp::Ordering::Equal
    };
    // the rows of one value of the first dimension are placed by their totals
    let mut firsts: HashMap<String, Count> = HashMap::new();
    for (keys, c) in list.iter() {
        firsts.entry(keys[0].clone()).or_default().merge(c);
    }
    list.sort_by(|a, b| {
        let mut o = cmp_dim(0, a, b);
        if o.is_eq() && !dims[0].timely() {
            let (x, y) = (&firsts[&a.0[0]], &firsts[&b.0[0]]);
            o = match sort {
                Sort::Messages => y.messages.cmp(&x.messages),
                Sort::Bytes => y.bytes.cmp(&x.bytes),
                Sort::First => x.first.cmp(&y.first),
                Sort::Last => y.last.cmp(&x.last),
                Sort::Name => {
                    names.label(dims[0], &a.0[0]).to_lowercase().cmp(&names.label(dims[0], &b.0[0]).to_lowercase())
                }
            };
            // with two dimensions the rows of one value of the first stay together
            if dims.len() == 2 && o.is_eq() {
                o = a.0[0].cmp(&b.0[0]);
            }
        }
        if o.is_eq() && dims.len() == 2 {
            o = cmp_dim(1, a, b);
            if o.is_eq() && !dims[1].timely() {
                o = b.1.messages.cmp(&a.1.messages);
            }
        }
        o.then_with(|| a.0.cmp(&b.0))
    });
}

fn row(names: &Names<'_>, dims: &[Dim], keys: &[String], c: &Count) -> Row {
    let mut d = Map::new();
    for (dim, k) in dims.iter().zip(keys) {
        names.fields(*dim, k, &mut d);
    }
    c.fields(&mut d);
    let label: Vec<String> = dims.iter().zip(keys).map(|(dim, k)| names.label(*dim, k)).collect();
    let text = format!(
        "{:>7}  {:>7} in  {:>7} out  {:>6} files  {:>9}  {:16}  {:16}  {}",
        c.messages,
        c.incoming,
        c.outgoing,
        c.files,
        human(c.bytes),
        chars(d["first"].as_str().unwrap_or_default(), 16),
        chars(d["last"].as_str().unwrap_or_default(), 16),
        label.join(" / ")
    );
    Row { json: d, text }
}

/// The summary record (User Story 4): the counts, the chats by kind and the authors.
fn summary(
    names: &Names<'_>,
    all: &Count,
    (chats, authors): (&HashSet<i64>, usize),
    sink: &mut dyn Sink,
) -> Result<Status> {
    let mut d = Map::new();
    all.fields(&mut d);
    let kind_of = |id: &i64| names.chats.get(id).map_or("", |c| c.kind);
    d.insert("chats".into(), Value::from(chats.len()));
    for kind in ["direct", "group", "community"] {
        d.insert(format!("{kind}_chats"), Value::from(chats.iter().filter(|c| kind_of(c) == kind).count()));
    }
    d.insert("authors".into(), Value::from(authors));
    let text = format!(
        "messages {} ({} in, {} out) in {} chats ({} direct, {} groups, {} communities) from {} authors; files {} ({}); {} - {}",
        all.messages,
        all.incoming,
        all.outgoing,
        chats.len(),
        d["direct_chats"],
        d["group_chats"],
        d["community_chats"],
        authors,
        all.files,
        human(all.bytes),
        d["first"].as_str().unwrap_or_default(),
        d["last"].as_str().unwrap_or_default()
    );
    sink.record(&Row { json: d, text })?;
    Ok(Status::Ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_periods() {
        assert_eq!(human(512), "512 B");
        assert_eq!(human(1536), "1.5 KB");
        assert_eq!(human(3 * 1024 * 1024 * 1024), "3.0 GB");
        let d = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap();
        assert_eq!(week(d("2027-01-01")), "2026-W53", "a week at the turn of the year belongs to its ISO year");
        assert_eq!(periods(Dim::Month, d("2026-11-20"), d("2027-01-02")), ["2026-11", "2026-12", "2027-01"]);
        assert_eq!(periods(Dim::Week, d("2026-12-28"), d("2027-01-04")), ["2026-W53", "2027-W01"]);
    }
}
