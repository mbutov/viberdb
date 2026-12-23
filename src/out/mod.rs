//! Output of records as text, tsv or JSON Lines.

mod sink;

pub use sink::{Record, Row, Sink};

use std::io::{self, BufWriter, Write};

use clap::ValueEnum;
use serde_json::{Map, Value};

use crate::base::error::Result;
use crate::base::json::plain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Tsv,
    Json,
}

/// One JSON line, non-ASCII kept as is.
pub fn json_line(v: &Value) -> String {
    v.to_string()
}

/// Indented JSON for a single object (`info --format json`).
pub fn json_pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// One TSV row; a field with a tab, a quote or a line break is quoted, quotes doubled (as CSV does).
pub fn tsv_row(fields: &[String]) -> String {
    if fields.len() == 1 && fields[0].is_empty() {
        return "\"\"\n".into();
    }
    let cells: Vec<String> =
        fields
            .iter()
            .map(|f| {
                if f.contains(['\t', '"', '\n', '\r']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.clone() }
            })
            .collect();
    cells.join("\t") + "\n"
}

/// Writes records as text, tsv or json lines, notes to another writer (stdout and stderr of the CLI).
pub struct Out {
    fmt: Format,
    w: BufWriter<Box<dyn Write>>,
    err: Box<dyn Write>,
    /// whether the reader of `w` has gone
    gone: fn() -> bool,
    header: bool,
    /// TSV: these columns, whatever the keys of a row (records of different kinds in one table)
    columns: Option<Vec<String>>,
}

impl Out {
    pub fn new(fmt: Format, w: Box<dyn Write>, err: Box<dyn Write>, gone: fn() -> bool) -> Out {
        Out { fmt, w: BufWriter::new(w), err, gone, header: false, columns: None }
    }

    fn row(&mut self, d: &Map<String, Value>, text: &str) -> io::Result<()> {
        match self.fmt {
            Format::Json => writeln!(self.w, "{}", json_line(&Value::Object(d.clone()))),
            Format::Tsv => {
                let cell = |v: &Value| plain(v).replace('\n', " / ");
                let (keys, vals): (Vec<String>, Vec<String>) = match &self.columns {
                    Some(cols) => (cols.clone(), cols.iter().map(|k| d.get(k).map(cell).unwrap_or_default()).collect()),
                    None => (d.keys().cloned().collect(), d.values().map(cell).collect()),
                };
                if !self.header {
                    self.w.write_all(tsv_row(&keys).as_bytes())?;
                    self.header = true;
                }
                self.w.write_all(tsv_row(&vals).as_bytes())
            }
            Format::Text => writeln!(self.w, "{text}"),
        }
    }
}

impl Sink for Out {
    fn record(&mut self, r: &dyn Record) -> Result<()> {
        Ok(self.row(&r.json(), &r.text())?)
    }

    fn object(&mut self, r: &dyn Record) -> Result<()> {
        let text = match self.fmt {
            Format::Json => json_pretty(&Value::Object(r.json())),
            Format::Tsv => json_line(&Value::Object(r.json())),
            Format::Text => r.text(),
        };
        self.line(&text)
    }

    fn trailer(&mut self, r: &dyn Record) -> Result<()> {
        match self.fmt {
            Format::Tsv => {
                self.flush()?;
                self.note(&r.text());
                Ok(())
            }
            Format::Json => self.line(&json_line(&Value::Object(r.json()))),
            Format::Text => self.line(&r.text()),
        }
    }

    fn columns(&mut self, cols: &[&str]) {
        self.columns = Some(cols.iter().map(std::string::ToString::to_string).collect());
    }

    fn header(&mut self, text: &str) -> Result<()> {
        if self.fmt == Format::Text { self.line(text) } else { Ok(()) }
    }

    fn heading(&mut self, text: &str) {
        if self.fmt == Format::Text {
            self.note(text);
        }
    }

    fn line(&mut self, text: &str) -> Result<()> {
        Ok(writeln!(self.w, "{text}")?)
    }

    /// Written after what is on its way to stdout; a closed or broken stderr is ignored.
    fn note(&mut self, msg: &str) {
        let _ = self.w.flush();
        let _ = writeln!(self.err, "{msg}");
    }

    fn closed(&self) -> bool {
        (self.gone)()
    }

    fn flush(&mut self) -> Result<()> {
        Ok(self.w.flush()?)
    }
}

/// An Out into memory, for the tests: the output and the notes.
#[cfg(test)]
pub fn captured(fmt: Format) -> (Out, Captured, Captured) {
    let (w, err) = (Captured::default(), Captured::default());
    (Out::new(fmt, Box::new(w.clone()), Box::new(err.clone()), || false), w, err)
}

/// A Write that keeps what was written.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Captured(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);

#[cfg(test)]
impl Captured {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.borrow().clone()).unwrap()
    }
}

#[cfg(test)]
impl Write for Captured {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_keeps_non_ascii() {
        let v = json!({"a": 1, "c": "Привет\n\"x\""});
        assert_eq!(json_line(&v), r#"{"a":1,"c":"Привет\n\"x\""}"#);
    }

    #[test]
    fn tsv_quoting() {
        let f = |v: &[&str]| tsv_row(&v.iter().map(std::string::ToString::to_string).collect::<Vec<_>>());
        assert_eq!(f(&["a", "b c", ""]), "a\tb c\t\n");
        assert_eq!(f(&["x\ty", "say \"hi\"", "r\r"]), "\"x\ty\"\t\"say \"\"hi\"\"\"\t\"r\r\"\n");
        assert_eq!(f(&[""]), "\"\"\n");
    }

    #[test]
    fn tsv_with_fixed_columns() {
        let (mut out, w, _) = captured(Format::Tsv);
        out.columns(&["event", "text", "deleted_for"]);
        let row = |v: Value| Row { json: v.as_object().unwrap().clone(), text: String::new() };
        out.record(&row(json!({"event": "message", "text": "hi", "extra": 1}))).unwrap();
        out.record(&row(json!({"event": "deleted", "deleted_for": "me"}))).unwrap();
        out.flush().unwrap();
        assert_eq!(w.text(), "event\ttext\tdeleted_for\nmessage\thi\t\ndeleted\t\tme\n");
    }
}
