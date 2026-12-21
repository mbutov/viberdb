//! Output of rows as text, tsv or JSON Lines, byte for byte as the Python version printed them:
//! JSON with ", " and ": " separators and non-ASCII kept, TSV quoted like Python's csv module.

use std::io::{self, BufWriter, Write};

use clap::ValueEnum;
use serde_json::ser::{Formatter, PrettyFormatter, Serializer};
use serde_json::{Map, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    Text,
    Tsv,
    Json,
}

/// serde_json formatter with Python's default separators: `{"a": 1, "b": [1, 2]}`.
struct PyFormatter;

impl Formatter for PyFormatter {
    fn begin_array_value<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }

    fn begin_object_key<W: ?Sized + Write>(&mut self, w: &mut W, first: bool) -> io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }

    fn begin_object_value<W: ?Sized + Write>(&mut self, w: &mut W) -> io::Result<()> {
        w.write_all(b": ")
    }
}

/// json.dumps(v, ensure_ascii=False)
pub fn py_json(v: &Value) -> String {
    let mut buf = Vec::new();
    let mut ser = Serializer::with_formatter(&mut buf, PyFormatter);
    serde::Serialize::serialize(v, &mut ser).expect("serializing a Value cannot fail");
    String::from_utf8(buf).expect("serde_json writes UTF-8")
}

/// json.dumps(v, ensure_ascii=False, indent=2)
pub fn py_json_pretty(v: &Value) -> String {
    let mut buf = Vec::new();
    let mut ser = Serializer::with_formatter(&mut buf, PrettyFormatter::with_indent(b"  "));
    serde::Serialize::serialize(v, &mut ser).expect("serializing a Value cannot fail");
    String::from_utf8(buf).expect("serde_json writes UTF-8")
}

/// Python's str() of a value: None, True/False, numbers, strings as is, lists as repr.
pub fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => py_repr(other),
    }
}

/// Python's repr() of a JSON-like value.
pub fn py_repr(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'")),
        Value::Array(a) => format!("[{}]", a.iter().map(py_repr).collect::<Vec<_>>().join(", ")),
        Value::Object(m) => {
            let items: Vec<String> = m.iter().map(|(k, v)| format!("'{k}': {}", py_repr(v))).collect();
            format!("{{{}}}", items.join(", "))
        }
    }
}

/// Python truthiness: None, False, 0, "" and empty containers are false.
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

/// One TSV row as Python's csv.writer(delimiter='\t', lineterminator='\n') writes it.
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
}

impl Out {
    pub fn new(fmt: Format) -> Out {
        Out::to(fmt, Box::new(io::stdout()))
    }

    pub fn to(fmt: Format, w: Box<dyn Write>) -> Out {
        Out { fmt, w: BufWriter::new(w), header: false }
    }

    pub fn row(&mut self, d: &Map<String, Value>, text: &str) -> io::Result<()> {
        match self.fmt {
            Format::Json => writeln!(self.w, "{}", py_json(&Value::Object(d.clone()))),
            Format::Tsv => {
                if !self.header {
                    let keys: Vec<String> = d.keys().cloned().collect();
                    self.w.write_all(tsv_row(&keys).as_bytes())?;
                    self.header = true;
                }
                let vals: Vec<String> = d
                    .values()
                    .map(|v| if v.is_null() { String::new() } else { py_str(v).replace('\n', " / ") })
                    .collect();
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
    fn json_like_python() {
        let v = json!({"a": 1, "b": [true, null], "c": "Привет\n\"x\"", "d": {}});
        assert_eq!(py_json(&v), r#"{"a": 1, "b": [true, null], "c": "Привет\n\"x\"", "d": {}}"#);
        assert_eq!(py_json_pretty(&json!({"a": [1], "b": []})), "{\n  \"a\": [\n    1\n  ],\n  \"b\": []\n}");
    }

    #[test]
    fn tsv_like_python_csv() {
        let f = |v: &[&str]| tsv_row(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(f(&["a", "b c", ""]), "a\tb c\t\n");
        assert_eq!(f(&["x\ty", "say \"hi\"", "r\r"]), "\"x\ty\"\t\"say \"\"hi\"\"\"\t\"r\r\"\n");
        assert_eq!(f(&[""]), "\"\"\n");
    }

    #[test]
    fn python_str() {
        assert_eq!(py_str(&json!(true)), "True");
        assert_eq!(py_str(&json!(null)), "None");
        assert_eq!(py_str(&json!(["a", 1])), "['a', 1]");
    }
}
