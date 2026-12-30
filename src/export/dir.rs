//! The export directory (spec 003 FR-009, FR-010, FR-011, FR-013): where it may be, what makes it an export,
//! private files written whole.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, abspath};

/// The file whose presence makes a directory an export, with the list of its chats.
pub const MARKER: &str = "viberdb-export.json";
/// The suffix of a file being written (research R7).
pub const PART: &str = ".part";

/// A chat as the table of contents lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub id: i64,
    pub name: String,
    pub kind: String,
    pub messages: usize,
    pub first: String,
    pub last: String,
    /// the avatar of the chat relative to the export directory, "" without one
    pub avatar: String,
}

/// What a previous run left: the account and the chats; empty for a new export.
#[derive(Debug, Default)]
pub struct Marker {
    pub account: String,
    pub chats: Vec<Listed>,
}

/// Checks `dir` and makes it ready (created private when missing): not inside the profile; empty, an
/// export of the same account, or taken with `force`. Returns it absolute with the previous marker.
pub fn prepare(dir: &Path, profile: Option<&Path>, force: bool, account: &str) -> Result<(PathBuf, Marker)> {
    let dir = abspath(dir);
    if let Some(profile) = profile
        && real(&dir).starts_with(real(profile))
    {
        return fail(format!(
            "{} is inside the Viber profile {}: viberdb never writes there; choose another directory",
            dir.display(),
            profile.display()
        ));
    }
    if !dir.exists() {
        paths::create_private_dir(&dir).at(&dir)?;
        return Ok((dir, Marker { account: account.into(), chats: Vec::new() }));
    }
    if !dir.is_dir() {
        return fail(format!("{} is not a directory", dir.display()));
    }
    let marker = dir.join(MARKER);
    if marker.exists() {
        let m = read_marker(&marker)?;
        if !m.account.is_empty() && !account.is_empty() && m.account != account {
            return fail(format!("{} is an export of another account; choose another directory", dir.display()));
        }
        return Ok((dir, m));
    }
    if fs::read_dir(&dir).at(&dir)?.next().is_some() && !force {
        return fail(format!(
            "{} is not empty and is not a viberdb export; pass --force to write into it (its other files are left \
             alone)",
            dir.display()
        ));
    }
    Ok((dir, Marker { account: account.into(), chats: Vec::new() }))
}

/// The path with its existing part resolved (symlinks), so that a profile reached through a link is seen.
fn real(p: &Path) -> PathBuf {
    let mut missing = Vec::new();
    let mut cur = p.to_path_buf();
    loop {
        if let Ok(r) = fs::canonicalize(&cur) {
            return missing.into_iter().rev().fold(r, |acc: PathBuf, part| acc.join(part));
        }
        match (cur.file_name().map(ToOwned::to_owned), cur.parent()) {
            (Some(name), Some(parent)) => {
                missing.push(name);
                cur = parent.to_path_buf();
            }
            _ => return p.to_path_buf(),
        }
    }
}

/// The marker of the export at `dir` with its path; an error when `dir` is not an export.
pub fn marker_of(dir: &Path) -> Result<(PathBuf, Marker)> {
    let path = dir.join(MARKER);
    if !path.is_file() {
        return fail(format!("{}: not a viberdb export (no {MARKER})", dir.display()));
    }
    let marker = read_marker(&path)?;
    Ok((path, marker))
}

pub fn read_marker(path: &Path) -> Result<Marker> {
    let v: Value = match serde_json::from_str(&fs::read_to_string(path).at(path)?) {
        Ok(v) => v,
        Err(e) => return fail(format!("{}: {e}", path.display())),
    };
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let chats = v
        .get("chats")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| {
            Some(Listed {
                id: c.get("id")?.as_i64()?,
                name: s(c, "name"),
                kind: s(c, "kind"),
                messages: usize::try_from(c.get("messages").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0),
                first: s(c, "first"),
                last: s(c, "last"),
                avatar: s(c, "avatar"),
            })
        })
        .collect();
    Ok(Marker { account: s(&v, "account"), chats })
}

/// The marker of the export (data-model): written last.
pub fn marker_json(m: &Marker, updated: &str) -> Value {
    let chats: Vec<Value> = m
        .chats
        .iter()
        .map(|c| {
            json!({"id": c.id, "name": c.name, "kind": c.kind, "messages": c.messages, "first": c.first,
                   "last": c.last, "avatar": c.avatar})
        })
        .collect();
    let mut o = Map::new();
    o.insert("viberdb_export".into(), Value::from(1));
    o.insert("account".into(), Value::from(m.account.clone()));
    o.insert("chats".into(), Value::Array(chats));
    o.insert("updated".into(), Value::from(updated));
    o.insert("viberdb".into(), Value::from(env!("CARGO_PKG_VERSION")));
    Value::Object(o)
}

/// Writes a private file whole: `<name>.part` first, renamed at the end (FR-011, FR-013).
pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        paths::create_private_dir(parent).at(parent)?;
    }
    let part = paths::with_suffix(path, PART);
    fs::write(&part, bytes).at(&part)?;
    paths::chmod(&part, 0o600).at(&part)?;
    fs::rename(&part, path).at(path)
}

/// Removes the `*.part` files an interrupted run left in the export `dir`: its own at the top, and those in the
/// directories of its `chats`. Other files of the user in a directory taken with `--force` are not ours.
pub fn remove_parts(dir: &Path, chats: impl Iterator<Item = i64>) {
    for name in ["style.css", "index.html", MARKER] {
        let _ = fs::remove_file(paths::with_suffix(&dir.join(name), PART));
    }
    for id in chats {
        parts_under(&dir.join(id.to_string()));
    }
}

/// The `*.part` files in `dir` and below; symbolic links are not followed.
fn parts_under(dir: &Path) {
    if fs::symlink_metadata(dir).is_ok_and(|m| m.is_symlink()) {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            parts_under(&p);
        } else if p.file_name().is_some_and(|n| n.to_string_lossy().ends_with(PART)) {
            let _ = fs::remove_file(&p);
        }
    }
}
