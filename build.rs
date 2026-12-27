//! Lists the files the binary carries (see src/setup/files.rs): `llms.txt`, `llms.ru.txt`, the skill
//! `skills/viberdb/SKILL.md`, the pages `docs/en/*.md`, `docs/ru/*.md`, the icons of the site and the pages
//! of the web interface `src/web/assets/*` (spec 022), packed into OUT_DIR/files.bin (build-support/archive.rs).
#![allow(clippy::expect_used, reason = "a build script fails loudly")]

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[path = "build-support/archive.rs"]
mod archive;
#[path = "build-support/winres.rs"]
mod winres;

/// The files outside the page directories.
const FILES: [&str; 7] = [
    "llms.txt",
    "llms.ru.txt",
    "skills/viberdb/SKILL.md",
    "docs/en/assets/favicon.svg",
    "docs/en/assets/logo.svg",
    "docs/en/assets/icon.svg",
    // the icon of the macOS application of the shortcut (spec 022 T047)
    "mcpb/icon.png",
];
/// The directories whose files of one extension go in whole: a file added there goes in without a change here.
const DIRS: [(&str, &[&str]); 3] =
    [("docs/en", &[".md"]), ("docs/ru", &[".md"]), ("src/web/assets", &[".html", ".css", ".js"])];

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let mut paths: Vec<String> = FILES.iter().map(ToString::to_string).collect();
    for (dir, kinds) in DIRS {
        paths.extend(pages(&root, dir, kinds));
    }
    let mut files = Vec::new();
    for p in &paths {
        println!("cargo:rerun-if-changed={p}");
        let content = fs::read(root.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
        files.push((p.clone(), content));
    }
    fs::write(out.join("files.bin"), archive::pack(&files).expect("the archive")).expect("OUT_DIR");
    println!("cargo:rerun-if-changed=build-support/archive.rs");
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

/// The files of `dir` with one of the extensions `kinds`, sorted; the directory is watched, so a new file
/// rebuilds the table.
fn pages(root: &Path, dir: &str, kinds: &[&str]) -> Vec<String> {
    println!("cargo:rerun-if-changed={dir}");
    let entries = fs::read_dir(root.join(dir)).unwrap_or_else(|e| panic!("{dir}: {e}"));
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| kinds.iter().any(|k| n.ends_with(k)))
        .map(|n| format!("{dir}/{n}"))
        .collect();
    names.sort();
    names
}
