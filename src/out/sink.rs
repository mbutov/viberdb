//! What a command gives: records and notes, never printed by the command itself.

use serde_json::{Map, Value};

use crate::base::error::Result;

/// One record of a command: the same fields for --format json, tsv (and the MCP server).
pub trait Record {
    /// Fields in their stable order (constitution V): the contract of the record.
    fn json(&self) -> Map<String, Value>;
    /// The line of --format text.
    fn text(&self) -> String;
}

/// A record given as its fields and its text.
pub struct Row {
    pub json: Map<String, Value>,
    pub text: String,
}

impl Record for Row {
    fn json(&self) -> Map<String, Value> {
        self.json.clone()
    }

    fn text(&self) -> String {
        self.text.clone()
    }
}

/// Where a command puts what it found: stdout and stderr of the CLI, tests.
pub trait Sink {
    fn record(&mut self, r: &dyn Record) -> Result<()>;
    /// The one record of a command (info): indented JSON, a JSON line in TSV, its text.
    fn object(&mut self, r: &dyn Record) -> Result<()>;
    /// The last record of a stream that has no row in a TSV table (the cursor of events): its text on
    /// stderr in TSV.
    fn trailer(&mut self, r: &dyn Record) -> Result<()>;
    /// TSV columns of the records that follow: a key a record lacks is an empty cell, one not listed is
    /// left out (records of different kinds in one table).
    fn columns(&mut self, cols: &[&str]);
    /// A line only in --format text: before the records (the column names of sql), between blocks of
    /// records (search with context).
    fn header(&mut self, text: &str) -> Result<()>;
    /// A heading for people, only in --format text, on stderr (the chat of messages).
    fn heading(&mut self, text: &str);
    /// A line of output in every format (a path, what install did).
    fn line(&mut self, text: &str) -> Result<()>;
    /// A note for the reader: a warning, a summary (stderr of the CLI).
    fn note(&mut self, msg: &str);
    /// The limit cut a list: `shown` of `total` matches were given.
    fn cut(&mut self, total: usize, shown: usize) {
        self.note(&format!("viberdb: {total} matches, {shown} shown (--limit)"));
    }
    /// The reader has gone: a command that follows Viber stops.
    fn closed(&self) -> bool;
    /// What was given so far reaches the reader (a command that follows Viber, before a pause).
    fn flush(&mut self) -> Result<()>;
}
