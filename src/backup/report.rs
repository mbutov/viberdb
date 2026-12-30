//! The backup copy read, not written: `--backup DIR` (the history of an account), `info --backup DIR` (what
//! the manifest says), `backup DIR --dry-run` (what the chat filter takes and skips); and the records of
//! `backup` as lines of text.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::manifest::{self, AccountEntry};
use super::{Outcome, accounts, filter, history, in_place};
use crate::base::error::Result;
use crate::base::paths::show;
use crate::history::Data;
use crate::store::decrypt::decrypt_in;
use crate::store::profile::Profile;

/// `--backup DIR`: the history of the account `--account` names (else the default one) and its entry.
pub fn open(dir: &Path, account: Option<&str>) -> Result<(PathBuf, AccountEntry)> {
    let m = manifest::load(dir)?;
    let entry = m.pick(account)?.clone();
    in_place::recover(dir, &entry);
    Ok((manifest::path_in(dir, &entry.history), entry))
}

/// `info --backup DIR` (FR-031): what the manifest says, without files and fingerprints.
pub fn info(dir: &Path) -> Result<Map<String, Value>> {
    let m = manifest::load(dir)?;
    let mut info = Map::new();
    info.insert("backup".into(), Value::from(show(dir)));
    for (k, v) in [("created", &m.created), ("updated", &m.updated), ("viberdb", &m.viberdb)] {
        info.insert(k.into(), Value::from(v.clone()));
    }
    info.insert("machine".into(), Value::from(m.machine.clone()));
    info.insert("platform".into(), Value::from(m.platform.clone()));
    let mut accounts = Vec::new();
    for a in &m.accounts {
        let mut v = account_info(a);
        let path = manifest::path_in(dir, &a.history);
        if !a.history.is_empty() && path.is_file() {
            in_place::recover(dir, a);
            let origins = history::origins(&path)?;
            if !origins.is_empty() {
                v["origins"] = origins.into();
            }
        }
        accounts.push(v);
    }
    info.insert("accounts".into(), accounts.into());
    Ok(info)
}

/// An account of the manifest for `info --backup` (spec FR-031): no files, no fingerprint.
fn account_info(a: &AccountEntry) -> Value {
    let changes: Vec<Value> = a
        .schema_changes
        .iter()
        .map(|k| serde_json::json!({"time": k.time, "from": k.from, "to": k.to, "previous": k.path}))
        .collect();
    serde_json::json!({
        "id": a.id, "nick": a.nick, "default": a.default, "in_profile": a.in_profile, "history": a.history,
        "state": a.state, "viber_version": a.viber_version, "schema_version": a.schema_version,
        "key_scheme": a.key_scheme, "messages": a.messages, "deleted": a.deleted, "files": a.files.len(),
        "schema_changes": changes,
    })
}

/// `backup DIR --dry-run` (spec 021 FR-008): per account, what the chat filter takes and skips of the profile,
/// and the chats of the copy in DIR it skips now (they stay in the copy until `forget`); nothing is written
/// into DIR. `access`: `--account` and `--key`.
pub fn dry_run(
    profile: &Profile,
    dir: &Path,
    (account, key): (Option<&str>, Option<&str>),
    filter: &filter::ChatFilter,
) -> Result<Outcome> {
    let m = if manifest::exists(dir) { Some(manifest::load(dir)?) } else { None };
    let cache_dir = crate::store::cache::default_dir();
    let (mut rows, mut notes) = (Vec::new(), Vec::new());
    for acc in accounts(profile, account)? {
        let d = decrypt_in(&cache_dir, profile, &acc, key, false)?;
        notes.extend(d.lag());
        let data = Data::open(&d.cache.db, Some(&acc.id))?;
        let skip =
            filter.skipped(&data, true, |n| notes.push(format!("viberdb: account {}: backup filter: {n}", acc.id)))?;
        let mut r = Map::new();
        r.insert("account".into(), acc.id.clone().into());
        let (taken, skipped): (Vec<&crate::history::Chat>, Vec<&crate::history::Chat>) =
            data.chats()?.iter().partition(|c| !skip.contains(&c.id));
        let sum = |v: &[&crate::history::Chat]| v.iter().map(|c| c.messages).sum::<i64>();
        r.insert("chats_taken".into(), taken.len().into());
        r.insert("messages_taken".into(), sum(&taken).into());
        r.insert("chats_skipped".into(), skipped.len().into());
        r.insert("messages_skipped".into(), sum(&skipped).into());
        let (mut copy_chats, mut copy_messages) = (0_usize, 0_i64);
        if let Some(e) = m.as_ref().and_then(|m| m.account(&acc.id)).filter(|e| !e.history.is_empty()) {
            in_place::recover(dir, e);
            let copy = Data::open(&manifest::path_in(dir, &e.history), Some(&acc.id))?;
            let skip = filter.skipped(&copy, true, |_| ())?;
            for c in copy.chats()?.iter().filter(|c| skip.contains(&c.id) && c.messages > 0) {
                copy_chats += 1;
                copy_messages += c.messages;
            }
        }
        r.insert("copy_chats_skipped".into(), copy_chats.into());
        r.insert("copy_messages_skipped".into(), copy_messages.into());
        rows.push(r);
    }
    Ok(Outcome { rows, notes, failed: false, lagging: false })
}

/// A record of `backup --dry-run` as a line of text.
pub fn dry_run_text(r: &Map<String, Value>) -> String {
    let f = |k: &str| crate::base::json::plain(r.get(k).unwrap_or(&Value::Null));
    format!(
        "{}: the filter takes {} chats ({} messages) and skips {} ({} messages); the copy has {} chats it skips \
         ({} messages), kept until `forget`",
        f("account"),
        f("chats_taken"),
        f("messages_taken"),
        f("chats_skipped"),
        f("messages_skipped"),
        f("copy_chats_skipped"),
        f("copy_messages_skipped")
    )
}

/// A summary record of `backup` as a line of text.
pub fn row_text(r: &Map<String, Value>) -> String {
    let f = |k: &str| crate::base::json::plain(r.get(k).unwrap_or(&Value::Null));
    if r.contains_key("problems") {
        return format!(
            "{}: {} files, {} problems, {} removed, {} restored",
            f("account"),
            f("files"),
            f("problems"),
            f("removed"),
            f("restored")
        );
    }
    let added = match f("added_messages").as_str() {
        "" | "0" => String::new(),
        n => format!(", {n} from added sources"),
    };
    format!(
        "{}: {} messages ({} new{added}, {} deleted in Viber), {} files copied, {} missing, {} bytes written; {}",
        f("account"),
        f("messages"),
        f("new_messages"),
        f("deleted"),
        f("files"),
        f("missing_files"),
        f("bytes"),
        f("path")
    )
}
