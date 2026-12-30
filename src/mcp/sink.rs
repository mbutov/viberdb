//! The sink of one call (spec 011 research R3-R5): a page of records as JSON with the 64-bit ids as
//! strings, the notes of the command, its lines and its cursor; a full page stops the command.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Map, Value};

use crate::base::error::{Error, Result};
use crate::out::{Record, Sink};

/// The fields that hold 64-bit ids, passed as strings (FR-003): clients lose precision above 2^53.
const IDS: [&str; 3] = ["token", "reply_to", "edit_of"];

/// What a command gave a call.
pub struct Page {
    offset: usize,
    size: usize,
    /// records given so far, those skipped by the offset too
    seen: usize,
    pub records: Vec<Value>,
    pub notes: Vec<String>,
    /// the matches and how many of them the limit let through, when it cut the list
    pub cut: Option<(usize, usize)>,
    pub lines: Vec<String>,
    /// the cursor of `events`
    pub cursor: Option<String>,
    /// a record came after the page was full
    pub more: bool,
    cancel: Arc<AtomicBool>,
}

impl Page {
    pub fn new(offset: usize, size: usize, cancel: Arc<AtomicBool>) -> Page {
        Page {
            offset,
            size,
            seen: 0,
            records: Vec::new(),
            notes: Vec::new(),
            cut: None,
            lines: Vec::new(),
            cursor: None,
            more: false,
            cancel,
        }
    }
}

/// The largest integer every client reads exactly (2^53 - 1).
const EXACT: u64 = (1 << 53) - 1;

/// A record with its 64-bit ids as strings, and other integers a client would round (`sql` names its columns itself).
pub fn ids_as_strings(mut m: Map<String, Value>) -> Value {
    for k in IDS {
        if let Some(v) = m.get_mut(k)
            && v.is_i64()
        {
            *v = Value::from(v.to_string());
        }
    }
    for v in m.values_mut() {
        if v.as_i64().is_some_and(|n| n.unsigned_abs() > EXACT) {
            *v = Value::from(v.to_string());
        }
    }
    Value::Object(m)
}

impl Sink for Page {
    fn record(&mut self, r: &dyn Record) -> Result<()> {
        self.seen += 1;
        if self.seen <= self.offset {
            return Ok(());
        }
        if self.records.len() >= self.size {
            self.more = true;
            return Err(Error::Stopped);
        }
        self.records.push(ids_as_strings(r.json()));
        Ok(())
    }

    fn object(&mut self, r: &dyn Record) -> Result<()> {
        self.records.push(ids_as_strings(r.json()));
        Ok(())
    }

    fn trailer(&mut self, r: &dyn Record) -> Result<()> {
        self.cursor = r.json().get("cursor").and_then(Value::as_str).map(str::to_string);
        Ok(())
    }

    fn columns(&mut self, _cols: &[&str]) {}

    fn header(&mut self, _text: &str) -> Result<()> {
        Ok(())
    }

    fn heading(&mut self, _text: &str) {}

    fn line(&mut self, text: &str) -> Result<()> {
        self.lines.push(text.to_string());
        Ok(())
    }

    fn note(&mut self, msg: &str) {
        self.notes.push(msg.trim_start_matches("viberdb: ").to_string());
    }

    fn cut(&mut self, total: usize, shown: usize) {
        self.cut = Some((total, shown));
        self.note(&format!("{total} matches, {shown} shown (--limit)"));
    }

    fn closed(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::out::Row;
    use serde_json::json;

    fn row(v: Value) -> Row {
        let Value::Object(json) = v else { unreachable!() };
        Row { json, text: String::new() }
    }

    #[test]
    fn a_page_after_an_offset_then_a_stop() {
        let mut p = Page::new(1, 2, Arc::new(AtomicBool::new(false)));
        for i in 0..3 {
            p.record(&row(json!({"n": i, "token": 7_000_000_000_000_000_001_i64, "reply_to": null}))).unwrap();
        }
        assert!(matches!(p.record(&row(json!({"n": 3}))), Err(Error::Stopped)));
        assert!(p.more);
        assert_eq!(p.records.len(), 2);
        assert_eq!(p.records[0], json!({"n": 1, "token": "7000000000000000001", "reply_to": null}));
        p.cut(5, 2);
        assert_eq!(p.cut, Some((5, 2)));
        assert_eq!(p.notes, ["5 matches, 2 shown (--limit)"]);
    }
}
