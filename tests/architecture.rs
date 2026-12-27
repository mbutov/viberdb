//! The structure of the code (spec 015, AGENTS.md "Code"): each layer of `src/` uses only the layers the
//! table below allows, and the names of Viber's tables appear in string literals only in `src/viber/`.
//! Code under `#[cfg(test)]` and test-only files are not looked at. Changing the table is a decision of
//! its own, made in a PR that says why.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Layer -> the layers it may use (besides itself).
const LAYERS: &[(&str, &[&str])] = &[
    ("base", &[]),
    ("viber", &["base"]),
    ("store", &["viber", "base"]),
    ("history", &["viber", "base"]),
    ("backup", &["history", "store", "viber", "base"]),
    // the chat export (spec 003)
    ("export", &["history", "base"]),
    ("out", &["base"]),
    ("setup", &["base"]),
    ("cmd", &["backup", "export", "history", "store", "out", "setup", "viber", "base"]),
    // the MCP server (spec 011): an entry of the program beside cli, which starts it
    ("mcp", &["cmd", "out", "setup", "base"]),
    // the web interface (spec 022): an entry beside cli and mcp, its API the MCP tools
    ("web", &["mcp", "cmd", "out", "setup", "base"]),
    ("cli", &["web", "mcp", "cmd", "out", "setup", "base"]),
    ("main", &["cli"]),
];

/// The tables of Viber: only `src/viber/` names them in SQL.
const VIBER_TABLES: [&str; 10] = [
    "Events",
    "Messages",
    "Reactions",
    "ChatInfo",
    "ChatRelation",
    "Contact",
    "Calls",
    "LikeRelation",
    "Versions",
    "Settings",
];

/// The code of a file without comments, as (code, string literals); `#[cfg(test)]` items are skipped.
struct Scanned {
    code: String,
    strings: Vec<String>,
    /// `#[cfg(test)] mod name;`: files that are tests only
    test_modules: Vec<String>,
}

fn scan(src: &str) -> Scanned {
    let b = src.as_bytes();
    let (mut code, mut strings, mut test_modules) = (String::new(), Vec::new(), Vec::new());
    let mut i = 0;
    while i < b.len() {
        if src[i..].starts_with("#[cfg(test)]") {
            let (end, module) = skip_item(src, i + "#[cfg(test)]".len());
            test_modules.extend(module);
            i = end;
        } else if let Some(end) = literal_end(src, i) {
            let lit = &src[i..end];
            if lit.starts_with('"') || lit.starts_with('r') {
                strings.push(lit.to_string());
            }
            code.push(' ');
            i = end;
        } else if src[i..].starts_with("//") {
            i += src[i..].find('\n').unwrap_or(src.len() - i);
        } else if src[i..].starts_with("/*") {
            i += src[i..].find("*/").map_or(src.len() - i, |n| n + 2);
        } else {
            let ch = src[i..].chars().next().unwrap();
            code.push(ch);
            i += ch.len_utf8();
        }
    }
    Scanned { code, strings, test_modules }
}

/// The end of a string or char literal starting at `i`, if one starts there.
fn literal_end(src: &str, i: usize) -> Option<usize> {
    let b = src.as_bytes();
    let prev_ident = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    if b[i] == b'"' {
        let mut j = i + 1;
        while j < b.len() && b[j] != b'"' {
            j += if b[j] == b'\\' { 2 } else { 1 };
        }
        return Some(j + 1);
    }
    if b[i] == b'r' && !prev_ident {
        let hashes = b[i + 1..].iter().take_while(|&&c| c == b'#').count();
        if b.get(i + 1 + hashes) == Some(&b'"') {
            let close = format!("\"{}", "#".repeat(hashes));
            let body = i + 2 + hashes;
            return Some(body + src[body..].find(&close)? + close.len());
        }
    }
    if b[i] == b'\'' {
        // a char literal ('{', '\n', '\''), not a lifetime ('a)
        if b.get(i + 1) == Some(&b'\\') {
            return Some(i + 3 + src[i + 3..].find('\'')? + 1);
        }
        let n = 1 + src[i + 1..].chars().next()?.len_utf8();
        return (b.get(i + n) == Some(&b'\'')).then_some(i + n + 1);
    }
    None
}

/// The end of the item after a `#[cfg(test)]` at `i` (other attributes, then up to `;` or the matching
/// `}`), and the name of a `mod name;`.
fn skip_item(src: &str, mut i: usize) -> (usize, Option<String>) {
    let b = src.as_bytes();
    let start = i;
    let mut depth = 0;
    while i < b.len() {
        if let Some(end) = literal_end(src, i) {
            i = end;
            continue;
        }
        if src[i..].starts_with("//") {
            i += src[i..].find('\n').unwrap_or(src.len() - i);
            continue;
        }
        match b[i] {
            b'{' | b'[' | b'(' => depth += 1,
            // the end of the block around the item (a field, an argument)
            b'}' | b']' | b')' if depth == 0 => return (i, None),
            b'}' | b']' | b')' => {
                depth -= 1;
                if depth == 0 && b[i] == b'}' {
                    return (i + 1, None);
                }
            }
            b',' if depth == 0 => return (i + 1, None),
            b';' if depth == 0 => {
                let item = src[start..i].trim();
                let module = item.rsplit_once("mod ").map(|(_, name)| name.trim().to_string());
                return (i + 1, module);
            }
            _ => {}
        }
        i += 1;
    }
    (i, None)
}

/// Every `.rs` under `dir`.
fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The layer of a file: its directory under src/, `main` for src/main.rs.
fn layer(rel: &Path) -> String {
    let mut parts = rel.components().skip(1);
    let first = parts.next().unwrap().as_os_str().to_string_lossy().into_owned();
    first.strip_suffix(".rs").map_or(first.clone(), str::to_string)
}

/// The layers a file names: `crate::<layer>`.
fn used(code: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = code;
    while let Some(at) = rest.find("crate::") {
        let before = rest[..at].chars().last();
        rest = &rest[at + "crate::".len()..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$') {
            continue;
        }
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        out.insert(name);
    }
    out
}

fn files() -> Vec<(String, Scanned)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut paths = Vec::new();
    rust_files(&root.join("src"), &mut paths);
    paths.sort();
    let scanned: Vec<(PathBuf, Scanned)> =
        paths.into_iter().map(|p| (p.clone(), scan(&fs::read_to_string(&p).unwrap()))).collect();
    // test-only files: declared by `#[cfg(test)] mod name;` next to them
    let mut test_only = BTreeSet::new();
    for (p, s) in &scanned {
        let dir = p.parent().unwrap();
        for m in &s.test_modules {
            test_only.insert(dir.join(format!("{m}.rs")));
        }
    }
    scanned
        .into_iter()
        .filter(|(p, _)| !test_only.contains(p))
        .map(|(p, s)| (p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"), s))
        .collect()
}

#[test]
fn layers_use_only_the_layers_below() {
    let table: BTreeMap<&str, &[&str]> = LAYERS.iter().copied().collect();
    let mut wrong = Vec::new();
    for (rel, s) in files() {
        let layer = layer(Path::new(&rel));
        let Some(allowed) = table.get(layer.as_str()) else {
            wrong.push(format!("{rel}: layer `{layer}` is not in the table of tests/architecture.rs"));
            continue;
        };
        for used in used(&s.code) {
            // `sample`: the synthetic databases of the unit tests
            if used != layer && !allowed.contains(&used.as_str()) && used != "sample" {
                wrong.push(format!("{rel}: crate::{used} (layer `{layer}` may use {allowed:?})"));
            }
        }
    }
    assert!(wrong.is_empty(), "dependencies against the layers:\n{}", wrong.join("\n"));
}

#[test]
fn only_the_viber_layer_names_viber_tables() {
    let mut wrong = Vec::new();
    for (rel, s) in files() {
        if rel.starts_with("src/viber/") {
            continue;
        }
        for lit in &s.strings {
            let words: Vec<&str> = lit.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
            // an XML element of the same name (the task definition of Windows has <Settings>) is not a table
            let as_tag = |t: &str| lit.matches(t).count() == lit.matches(&format!("<{t}>")).count() * 2;
            if let Some(t) = VIBER_TABLES.iter().find(|t| words.contains(t) && !as_tag(t)) {
                wrong.push(format!("{rel}: {t} in {lit}"));
            }
        }
    }
    assert!(wrong.is_empty(), "Viber's tables outside src/viber/ (use viber::sql):\n{}", wrong.join("\n"));
}

#[test]
fn the_scanner_skips_tests_comments_and_literals() {
    let s = scan(
        "use crate::base::x; // crate::cmd\nfn f() { let s = \"crate::out {\"; let c = '{'; }\n\
         #[cfg(test)]\nmod tests { fn g() { crate::cli::main(); let s = \"}\"; } }\n#[cfg(test)]\nmod fixtures;\n",
    );
    assert_eq!(used(&s.code), BTreeSet::from(["base".to_string()]));
    assert_eq!(s.strings, ["\"crate::out {\""]);
    assert_eq!(s.test_modules, ["fixtures"]);
}
