//! Lists the files the binary carries (see src/setup/files.rs): `llms.txt`, `llms.ru.txt`, the skill
//! `skills/viberdb/SKILL.md` and the pages `docs/en/*.md`, `docs/ru/*.md`, as a table of (path, text) in
//! OUT_DIR/files.rs.
#![allow(clippy::expect_used, reason = "a build script fails loudly")]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "build-support/winres.rs"]
mod winres;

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
    icon(&root, &out);
}

/// viberdb.exe gets the icon of viberdb (an MSVC target: its linker takes the `.res` file as it is).
fn icon(root: &Path, out: &Path) {
    let ico = root.join("assets/viberdb.ico");
    println!("cargo:rerun-if-changed=assets/viberdb.ico");
    println!("cargo:rerun-if-changed=build-support/winres.rs");
    let windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|v| v == "windows");
    let msvc = env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|v| v == "msvc");
    if !(windows && msvc) {
        return;
    }
    let res = winres::res_of_ico(&fs::read(&ico).expect("assets/viberdb.ico")).expect("an .ico file");
    let path = out.join("viberdb.res");
    fs::write(&path, res).expect("OUT_DIR");
    println!("cargo:rustc-link-arg-bins={}", path.display());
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
