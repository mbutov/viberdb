//! Prepares the files the binary carries (see src/setup/bundle.rs): llms-full.txt, the English pages of the
//! documentation site in one file.
#![allow(clippy::expect_used, reason = "a build script fails loudly")]

use std::env;
use std::fs;
use std::path::PathBuf;

/// The pages of llms-full.txt, in the order of the site.
const PAGES: [&str; 4] = ["index", "changes", "keys", "schema"];

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));

    let mut full = String::new();
    for page in PAGES {
        let path = format!("docs/en/{page}.md");
        println!("cargo:rerun-if-changed={path}");
        full += &fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        full += "\n";
    }
    fs::write(out.join("llms-full.txt"), full).expect("OUT_DIR");
}
