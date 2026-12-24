//! Lists the files the binary carries (see src/setup/files.rs): `llms.txt`, `llms.ru.txt`, the skill
//! `skills/viberdb/SKILL.md` and the pages `docs/en/*.md`, `docs/ru/*.md`, as a table of (path, text) in
//! OUT_DIR/files.rs.
#![allow(clippy::expect_used, reason = "a build script fails loudly")]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// The files outside the page directories.
const FILES: [&str; 3] = ["llms.txt", "llms.ru.txt", "skills/viberdb/SKILL.md"];
/// The directories whose pages (`*.md`) go in whole: a page added there goes in without a change here.
const DIRS: [&str; 2] = ["docs/en", "docs/ru"];

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let mut paths: Vec<String> = FILES.iter().map(ToString::to_string).collect();
    for dir in DIRS {
        paths.extend(pages(&root, dir));
    }
    let mut table = String::from("&[\n");
    for p in &paths {
        println!("cargo:rerun-if-changed={p}");
        let file = root.join(p).display().to_string();
        table += &format!("    ({p:?}, include_str!({file:?})),\n");
    }
    table += "]\n";
    fs::write(out.join("files.rs"), table).expect("OUT_DIR");
}

/// The `*.md` pages of `dir`, sorted; the directory is watched, so a new page rebuilds the table.
fn pages(root: &Path, dir: &str) -> Vec<String> {
    println!("cargo:rerun-if-changed={dir}");
    let entries = fs::read_dir(root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".md"))
        .map(|n| format!("{dir}/{n}"))
        .collect();
    names.sort();
    names
}
