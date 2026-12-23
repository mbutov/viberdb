//! `search --summary --by chat`: a row per chat with the number of matches and the time of the first and
//! the last (FR-012); no texts (SC-006).

use std::collections::HashMap;

use serde_json::{Map, Value};

use crate::base::error::Result;
use crate::history::{Data, Query, ts_local};
use crate::out::{Row, Sink};

use super::super::Status;
use super::super::render::chars;

/// The matches of one chat.
#[derive(Default)]
struct Count {
    messages: usize,
    first: i64,
    last: i64,
}

/// Every match counted per chat; rows by the number of matches, then the last one; `limit` rows at most.
pub fn run(data: &Data, q: &Query<'_>, limit: i64, sink: &mut dyn Sink) -> Result<Status> {
    let mut counts: HashMap<i64, Count> = HashMap::new();
    data.search(q, |h| {
        let ts = h.message.ts_ms();
        let c =
            counts.entry(h.message.chat_id.as_i64().unwrap_or(0)).or_insert(Count { first: ts, ..Count::default() });
        c.messages += 1;
        c.first = c.first.min(ts);
        c.last = c.last.max(ts);
        Ok(())
    })?;
    let mut rows: Vec<(i64, Count)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.messages.cmp(&a.1.messages).then(b.1.last.cmp(&a.1.last)).then(a.0.cmp(&b.0)));
    let chats = data.chats()?;
    let limit = usize::try_from(limit).ok().filter(|&l| l > 0).unwrap_or(usize::MAX);
    for (id, c) in rows.into_iter().take(limit) {
        let chat = chats.iter().find(|x| x.id == id);
        let name = chat.map_or_else(String::new, |x| x.name.clone());
        let kind = chat.map_or("", |x| x.kind);
        let (first, last) = (ts_local(&Value::from(c.first)), ts_local(&Value::from(c.last)));
        let mut json = Map::new();
        json.insert("chat_id".into(), Value::from(id));
        json.insert("chat".into(), Value::from(name.clone()));
        json.insert("kind".into(), Value::from(kind));
        json.insert("messages".into(), Value::from(c.messages));
        json.insert("first".into(), Value::from(first.clone()));
        json.insert("last".into(), Value::from(last.clone()));
        let text =
            format!("{id:>6}  {kind:6}  {:>6}  {:16}  {:16}  {name}", c.messages, chars(&first, 16), chars(&last, 16));
        sink.record(&Row { json, text })?;
    }
    Ok(Status::Ok)
}
