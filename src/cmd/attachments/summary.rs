//! `attachments --summary`: the totals of the files by chat, type, sender or month (FR-005, FR-006), the
//! orphans and the total row.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use serde_json::{Map, Value};

use super::records::disk_size;
use super::{By, State};
use crate::base::error::Result;
use crate::base::json::plain;
use crate::history::{Data, Found, Message, ts_local};
use crate::out::{Row, Sink};

/// The totals of one group of `--summary` (FR-005, FR-006).
#[derive(Default)]
struct Total {
    files: u64,
    bytes: u64,
    no_size: u64,
    found: u64,
    /// the files on disk of the group, each once (FR-006)
    disk: HashMap<PathBuf, u64>,
    thumbnails: u64,
    missing: u64,
    no_profile: u64,
    first: i64,
    last: i64,
}

impl Total {
    fn add(&mut self, m: &Message, state: State, path: &str) {
        let ts = m.ts_ms();
        if self.files == 0 {
            (self.first, self.last) = (ts, ts);
        }
        self.files += 1;
        match m.file_bytes() {
            Some(b) => self.bytes += b,
            None => self.no_size += 1,
        }
        match state {
            State::Found(Found::File) => {
                self.found += 1;
                if let Some(size) = disk_size(path) {
                    self.disk.insert(PathBuf::from(path), size);
                }
            }
            State::Found(Found::Thumbnail) => self.thumbnails += 1,
            State::Found(Found::Missing) => self.missing += 1,
            State::NoProfile | State::Orphan => self.no_profile += 1,
        }
        self.first = self.first.min(ts);
        self.last = self.last.max(ts);
    }

    fn merge(&mut self, o: &Total) {
        if self.files == 0 {
            (self.first, self.last) = (o.first, o.last);
        }
        self.files += o.files;
        self.bytes += o.bytes;
        self.no_size += o.no_size;
        self.found += o.found;
        self.disk.extend(o.disk.iter().map(|(p, s)| (p.clone(), *s)));
        self.thumbnails += o.thumbnails;
        self.missing += o.missing;
        self.no_profile += o.no_profile;
        self.first = self.first.min(o.first);
        self.last = self.last.max(o.last);
    }

    fn fields(&self, d: &mut Map<String, Value>) {
        let (first, last) = if self.files == 0 {
            (String::new(), String::new())
        } else {
            (ts_local(&Value::from(self.first)), ts_local(&Value::from(self.last)))
        };
        for (k, v) in [("files", self.files), ("bytes", self.bytes), ("unsized", self.no_size), ("found", self.found)] {
            d.insert(k.into(), Value::from(v));
        }
        d.insert("disk_bytes".into(), Value::from(self.disk.values().sum::<u64>()));
        for (k, v) in [("thumbnails", self.thumbnails), ("missing", self.missing), ("no_profile", self.no_profile)] {
            d.insert(k.into(), Value::from(v));
        }
        d.insert("first".into(), Value::from(first));
        d.insert("last".into(), Value::from(last));
    }
}

/// The first fields of a row of `--summary` and its totals.
type Group = (Map<String, Value>, Total);

/// The groups of `--summary` by their key.
#[derive(Default)]
pub(super) struct Groups {
    by_key: HashMap<String, Group>,
}

impl Groups {
    pub(super) fn add(&mut self, m: &Message, state: State, path: &str, by: By) {
        let mut d = Map::new();
        let key = match by {
            By::Chat => {
                d.insert("chat_id".into(), m.chat_id.clone());
                plain(&m.chat_id)
            }
            By::Type => {
                d.insert("type".into(), Value::from(m.kind.clone()));
                m.kind.clone()
            }
            By::From => {
                // two people may have one name
                d.insert("sender".into(), Value::from(m.sender.clone()));
                d.insert("sender_id".into(), m.sender_id.map_or(Value::Null, Value::from));
                m.sender_id.map_or_else(|| m.sender.clone(), |id| id.to_string())
            }
            By::Month => {
                let month: String = m.time.chars().take(7).collect();
                d.insert("month".into(), Value::from(month.clone()));
                month
            }
        };
        self.by_key.entry(key).or_insert_with(|| (d, Total::default())).1.add(m, state, path);
    }

    /// The rows, the most files first, then the orphans (with `--orphans`) and the total row.
    pub(super) fn write(self, data: &Data, orphans: &[PathBuf], by: By, sink: &mut dyn Sink) -> Result<()> {
        let names: HashMap<i64, String> = data.chats()?.iter().map(|c| (c.id, c.name.clone())).collect();
        let mut rows: Vec<(String, Group)> = self.by_key.into_iter().collect();
        rows.sort_by(|a, b| b.1.1.files.cmp(&a.1.1.files).then(a.0.cmp(&b.0)));
        let mut all = Total::default();
        let dimension = match by {
            By::Chat => "chat_id",
            By::Type => "type",
            By::From => "sender",
            By::Month => "month",
        };
        for (_, (d, t)) in &rows {
            all.merge(t);
            let mut d = d.clone();
            if by == By::Chat {
                let name = d["chat_id"].as_i64().and_then(|i| names.get(&i)).cloned().unwrap_or_default();
                d.insert("chat".into(), Value::from(name));
            }
            sink.record(&group_row(d, t, "group"))?;
        }
        if !orphans.is_empty() {
            let mut t = Total::default();
            for f in orphans {
                t.found += 1;
                t.files += 1;
                t.no_size += 1;
                t.disk.insert(f.clone(), fs::metadata(f).map_or(0, |m| m.len()));
            }
            let mut d = Map::new();
            d.insert(dimension.into(), Value::Null);
            sink.record(&group_row(d, &t, "orphans"))?;
        }
        let mut d = Map::new();
        d.insert(dimension.into(), Value::Null);
        sink.record(&group_row(d, &all, "total"))
    }
}

/// A row of `--summary`: its group, its totals, and `row` (`group`, `orphans`, `total`).
fn group_row(mut d: Map<String, Value>, t: &Total, row: &str) -> Row {
    t.fields(&mut d);
    d.insert("row".into(), Value::from(row));
    let label = match row {
        "group" => {
            d.iter().find(|(k, _)| *k == "chat").or_else(|| d.iter().next()).map(|(_, v)| plain(v)).unwrap_or_default()
        }
        other => other.to_string(),
    };
    let text = format!(
        "{:>6} files  {:>12} bytes  {:>6} found  {:>12} on disk  {:>6} thumbnails  {:>6} missing  {label}",
        t.files,
        t.bytes,
        t.found,
        t.disk.values().sum::<u64>(),
        t.thumbnails,
        t.missing
    );
    Row { json: d, text }
}
