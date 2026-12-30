//! The query samples of docs/en/queries.md (spec 014 FR-004, FR-005): each runs through `viberdb sql` on
//! the synthetic history of every supported schema (tests/support/history.rs with `samples_sql`) and gives
//! the output of tests/golden/samples/<N>.tsv - the same for every schema, since the history is the same.
//! `VIBERDB_BLESS=1 cargo test --test samples` writes the files anew; review their diff.
//!
//! Unix only: the samples print local time, and the test sets it to UTC through TZ, which Windows does not
//! read.
#![cfg(unix)]

use std::fs;
use std::path::Path;
use std::process::Command;

#[path = "support/history.rs"]
mod history;

use history::Schema;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");
const EN: &str = include_str!("../docs/en/queries.md");
const RU: &str = include_str!("../docs/ru/queries.md");

/// A sample: its number, and its SQL blocks with the schemas each is for.
struct Sample {
    number: String,
    blocks: Vec<(Vec<i64>, String)>,
}

/// The schemas of a block from its first line: `-- schema 69`, `-- schemas 83, 85`.
fn schemas_of(first: &str) -> Vec<i64> {
    let list = first.trim().strip_prefix("-- schemas ").or_else(|| first.trim().strip_prefix("-- schema "));
    let list = list.unwrap_or_else(|| panic!("a sample block starts with -- schema(s): {first}"));
    list.split(',').map(|n| n.trim().parse().unwrap_or_else(|_| panic!("schema {n}"))).collect()
}

/// The samples of a page: the headings `### N. ...` and the ```sql blocks under them.
fn samples(page: &str) -> Vec<Sample> {
    let mut out: Vec<Sample> = Vec::new();
    let mut block: Option<Vec<&str>> = None;
    for line in page.lines() {
        match (&mut block, line.trim()) {
            (None, "```sql") => block = Some(Vec::new()),
            (Some(lines), "```") => {
                let lines = std::mem::take(lines);
                block = None;
                let sample = out.last_mut().unwrap_or_else(|| panic!("a block before the first sample"));
                sample.blocks.push((schemas_of(lines[0]), lines[1..].join("\n")));
            }
            (Some(lines), _) => lines.push(line),
            (None, _) => {
                if let Some(rest) = line.strip_prefix("### ") {
                    let number = rest.split('.').next().unwrap_or_default().to_string();
                    out.push(Sample { number, blocks: Vec::new() });
                }
            }
        }
    }
    out
}

/// The output of `viberdb sql` in TSV on `db`, local time UTC; stderr and the exit code when there are any.
fn run(db: &Path, query: &str) -> String {
    let tmp = db.parent().unwrap();
    let r = Command::new(BIN)
        .args(["--plain", db.to_str().unwrap(), "--format", "tsv", "sql", query])
        .env("TZ", "UTC")
        .env("HOME", tmp)
        .env("XDG_CACHE_HOME", tmp.join("cache"))
        .output()
        .unwrap();
    let mut s = String::from_utf8(r.stdout).unwrap();
    let err = String::from_utf8(r.stderr).unwrap();
    if !err.is_empty() || !r.status.success() {
        s += &format!("--- stderr\n{err}--- exit {}\n", r.status.code().unwrap_or(-1));
    }
    s
}

#[test]
fn every_sample_gives_its_answer_on_every_schema() {
    let all = samples(EN);
    assert!(!all.is_empty() && all.len() <= 10, "FR-004: at most 10 samples, {} found", all.len());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join("samples");
    let bless = std::env::var_os("VIBERDB_BLESS").is_some_and(|v| v == "1");
    let mut failed = Vec::new();
    for schema in Schema::ALL {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        history::write(&db, schema);
        rusqlite::Connection::open(&db).unwrap().execute_batch(&history::samples_sql(schema)).unwrap();
        for sample in &all {
            let n = schema.number();
            let mut mine = sample.blocks.iter().filter(|(s, _)| s.contains(&n));
            let (Some((_, query)), None) = (mine.next(), mine.next()) else {
                panic!("sample {}: not exactly one block for schema {n}", sample.number);
            };
            let got = run(&db, query);
            let path = dir.join(format!("{:0>2}.tsv", sample.number));
            if bless && schema == Schema::S69 {
                fs::create_dir_all(&dir).unwrap();
                fs::write(&path, &got).unwrap();
                continue;
            }
            let want = fs::read_to_string(&path).unwrap_or_default();
            if got != want || got.contains("--- exit") {
                failed.push(format!("sample {} on schema {n}:\n{got}", sample.number));
            }
        }
    }
    assert!(failed.is_empty(), "samples differ from tests/golden/samples:\n{}", failed.join("\n"));
}

/// The Russian page has the same samples with the same SQL: the queries are not translated.
#[test]
fn the_russian_page_has_the_same_queries() {
    let (en, ru) = (samples(EN), samples(RU));
    assert_eq!(en.len(), ru.len());
    for (a, b) in en.iter().zip(&ru) {
        assert_eq!(a.number, b.number);
        assert_eq!(a.blocks, b.blocks, "sample {}", a.number);
    }
}

/// Every schema viberdb reads has a synthetic database (constitution VI): the golden outputs run on it.
#[test]
fn every_described_schema_has_a_synthetic_database() {
    let code = include_str!("../src/viber/schema.rs");
    let list = code.split_once("pub const DESCRIBED").unwrap().1.split_once('=').unwrap().1.split_once(';').unwrap().0;
    let described: Vec<&str> = list.split('"').skip(1).step_by(2).collect();
    let made: Vec<String> = Schema::OLD.into_iter().chain(Schema::ALL).map(Schema::name).collect();
    assert_eq!(described, made);
}
