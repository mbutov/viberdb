//! Prepares the files the binary carries (see src/setup/bundle.rs): llms-full.txt, the English pages of the
//! documentation site in one file, and schema.txt, the pages of the database (`docs schema`).
#![allow(clippy::expect_used, reason = "a build script fails loudly")]

use std::env;
use std::fs;
use std::path::PathBuf;

/// The pages of llms-full.txt, in the order of the site.
const PAGES: [&str; 7] = ["index", "changes", "keys", "schema", "codes", "queries", "versions"];
/// The pages of `docs schema` (spec 014 FR-007): the tables, the codes, the samples, the versions and
/// transitions.
const SCHEMA_PAGES: [&str; 4] = ["schema", "codes", "queries", "versions"];

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    fs::write(out.join("llms-full.txt"), joined(&PAGES)).expect("OUT_DIR");
    fs::write(out.join("schema.txt"), joined(&SCHEMA_PAGES)).expect("OUT_DIR");
}

/// The English pages, one after another.
fn joined(pages: &[&str]) -> String {
    let mut full = String::new();
    for page in pages {
        let path = format!("docs/en/{page}.md");
        println!("cargo:rerun-if-changed={path}");
        full += &fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        full += "\n";
    }
    full
}
