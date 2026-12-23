//! Output of rows as text, tsv or JSON Lines.

use std::io::{self, BufWriter, Write};

use clap::ValueEnum;
use serde_json::{Map, Value};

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

/// A value as text: strings as they are, null empty, lists joined with ", ", objects as JSON.
pub fn plain(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(plain).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// Whether a value counts as given: null, false, 0, "" and empty containers do not.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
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

/// Writes rows as text, tsv or json lines to stdout.
pub struct Out {
    pub fmt: Format,
    w: BufWriter<Box<dyn Write>>,
    header: bool,
    /// TSV: these columns, whatever the keys of a row (records of different kinds in one table)
    columns: Option<Vec<String>>,
}

impl Out {
    pub fn new(fmt: Format) -> Out {
        Out::to(fmt, Box::new(io::stdout()))
    }

    pub fn to(fmt: Format, w: Box<dyn Write>) -> Out {
        Out { fmt, w: BufWriter::new(w), header: false, columns: None }
    }

    /// TSV rows with these columns: a key a row lacks is an empty cell, one not listed is left out.
    pub fn columns(&mut self, cols: &[&str]) {
        self.columns = Some(cols.iter().map(std::string::ToString::to_string).collect());
    }

    pub fn row(&mut self, d: &Map<String, Value>, text: &str) -> io::Result<()> {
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

    pub fn line(&mut self, text: &str) -> io::Result<()> {
        writeln!(self.w, "{text}")
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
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
        let shared = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        struct Sink(std::rc::Rc<std::cell::RefCell<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, b: &[u8]) -> io::Result<usize> {
                self.0.borrow_mut().extend_from_slice(b);
                Ok(b.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut out = Out::to(Format::Tsv, Box::new(Sink(shared.clone())));
        out.columns(&["event", "text", "deleted_for"]);
        let row = |v: Value| v.as_object().unwrap().clone();
        out.row(&row(json!({"event": "message", "text": "hi", "extra": 1})), "").unwrap();
        out.row(&row(json!({"event": "deleted", "deleted_for": "me"})), "").unwrap();
        out.flush().unwrap();
        drop(out);
        assert_eq!(
            String::from_utf8(shared.borrow().clone()).unwrap(),
            "event\ttext\tdeleted_for\nmessage\thi\t\ndeleted\t\tme\n"
        );
    }

    #[test]
    fn plain_text() {
        assert_eq!(plain(&json!(true)), "true");
        assert_eq!(plain(&json!(null)), "");
        assert_eq!(plain(&json!(["a", 1])), "a, 1");
    }
}
