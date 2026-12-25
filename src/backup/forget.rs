//! `viberdb forget DIR` (spec 020 US2, FR-004, FR-005): chosen messages leave the backup copy - its current
//! and older histories, the files copied for them, the manifest - and the deletion journal of the cache. The
//! histories are rewritten with `secure_delete` and VACUUM, so no byte of the texts stays in them.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{Map, Value};

use super::manifest::{self, AccountEntry};
use super::{Outcome, history, lock, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::history::{Data, Query};
use crate::viber::merge as sql;
use crate::viber::schema::Generation;

/// Which messages to forget: all the filters given must hold (at least one is given).
pub struct Filter<'a> {
    /// chats by id, name, part of a name or phone, as the reading commands take them
    pub chats: &'a [String],
    /// epoch ms
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub tokens: &'a [i64],
    /// only the messages the owner deleted: lost (`me`), or the owner's own deleted for everyone
    pub deleted_by_me: bool,
}

impl Filter<'_> {
    /// Whether the message `m` of the chat `chat` (named `name`) of an export is chosen: a chat by its id, or
    /// a name that contains the text given (case and "ё" folded).
    pub fn picks_in_export(&self, chat: i64, name: &str, m: &crate::history::Message) -> bool {
        let fold = crate::history::fold;
        let chat_fits = self.chats.is_empty()
            || self.chats.iter().any(|c| c.trim() == chat.to_string() || fold(name).contains(&fold(c.trim())));
        let ts = m.ts_ms();
        let token = m.token.as_i64().unwrap_or(0);
        let own = m.deleted.as_ref().is_some_and(|d| d.scope == "me" || (d.scope == "everyone" && m.outgoing));
        chat_fits
            && self.since.is_none_or(|s| ts >= s)
            && self.until.is_none_or(|u| ts < u)
            && (self.tokens.is_empty() || self.tokens.contains(&token))
            && (!self.deleted_by_me || own)
    }
}

/// What a history gives up: the EventIDs and the tokens of its chosen messages.
fn chosen(path: &Path, account: &str, f: &Filter<'_>) -> Result<Vec<(i64, i64)>> {
    let data = Data::open(path, Some(account))?;
    let mut chats = Vec::new();
    for c in f.chats {
        // a chat this history does not have: nothing of it here
        if let Ok(chat) = data.resolve_chat(c) {
            chats.push(chat.id);
        }
    }
    if !f.chats.is_empty() && chats.is_empty() {
        return Ok(Vec::new());
    }
    let q = Query {
        chat_ids: (!f.chats.is_empty()).then_some(chats.as_slice()),
        since: f.since,
        until: f.until,
        ..Default::default()
    };
    let mut out = Vec::new();
    data.messages(&q, |m| {
        let token = m.token.as_i64().unwrap_or(0);
        let own = m.deleted.as_ref().is_some_and(|d| d.scope == "me" || (d.scope == "everyone" && m.outgoing));
        if (f.tokens.is_empty() || f.tokens.contains(&token)) && (!f.deleted_by_me || own) {
            out.push((m.event_id, token));
        }
        Ok(())
    })?;
    Ok(out)
}

/// `path` without the messages `gone`, written as `to` (a new file; `path` stays as it was).
fn rewrite(path: &Path, to: &Path, gone: &[(i64, i64)]) -> Result<()> {
    fs::copy(path, to).at(to)?;
    crate::base::paths::chmod(to, 0o600).at(to)?;
    let con = Connection::open(to)?;
    con.execute_batch("PRAGMA foreign_keys = OFF; PRAGMA secure_delete = ON; BEGIN")?;
    let generation = Generation::of(&con, "main")?;
    let reactions = sql::has_reactions(&con, "main")?;
    for &(id, token) in gone {
        for q in sql::forget_message(generation) {
            let mut st = con.prepare(q)?;
            if st.parameter_count() == 0 {
                st.execute([])?;
            } else {
                st.execute(rusqlite::params![id, token])?;
            }
        }
        if reactions {
            con.execute(sql::FORGET_REACTIONS, [token])?;
        }
        con.execute("delete from main.ViberdbDeleted where EventID = ?1", [id])?;
        con.execute("delete from main.ViberdbOrigin where EventID = ?1", [id])?;
    }
    if generation == Generation::V27 {
        for q in sql::forget_sides(&con)? {
            con.execute_batch(q)?;
        }
    }
    con.execute_batch("COMMIT; VACUUM")?;
    Ok(())
}

/// One record of the report: what left a place of an account.
fn row(account: &str, place: &str, removed: usize) -> Map<String, Value> {
    let mut r = Map::new();
    r.insert("account".into(), account.into());
    r.insert("place".into(), place.into());
    r.insert("removed".into(), removed.into());
    r
}

/// `forget` on the copy in `dir` (and the journals in `cache_dir`); with `dry_run` nothing changes.
pub fn run(dir: &Path, f: &Filter<'_>, dry_run: bool, cache_dir: &Path) -> Result<Outcome> {
    if !manifest::exists(dir) {
        return fail(format!("{}: not a backup copy (no viberdb-backup.json)", dir.display()));
    }
    let _lock = lock(dir)?;
    let mut m = manifest::load(dir)?;
    let (mut rows, mut notes, mut removals) = (Vec::new(), Vec::new(), Vec::new());
    for entry in &mut m.accounts {
        let tokens = forget_account(dir, entry, f, dry_run, (&mut rows, &mut removals))?;
        if !tokens.is_empty() {
            let journal = cache_dir.join(format!("{}.deleted.db", entry.id));
            let n = forget_in_journal(&journal, &tokens, dry_run)?;
            rows.push(row(&entry.id, "journal", n));
        }
    }
    if !dry_run && !removals.is_empty() {
        manifest::save(dir, &m)?;
        for p in removals {
            let _ = fs::remove_file(p);
        }
    }
    if f.tokens.is_empty() && !f.deleted_by_me {
        notes.push(
            "viberdb: a message that is still in Viber comes back at the next `backup` unless it is deleted there too"
                .to_string(),
        );
    }
    Ok(Outcome { rows, notes, failed: false })
}

/// The account `entry` of the copy: its histories and files; the tokens forgotten.
fn forget_account(
    dir: &Path,
    entry: &mut AccountEntry,
    f: &Filter<'_>,
    dry_run: bool,
    (rows, removals): (&mut Vec<Map<String, Value>>, &mut Vec<PathBuf>),
) -> Result<HashSet<i64>> {
    let mut tokens = HashSet::new();
    if !entry.history.is_empty() {
        let current = manifest::path_in(dir, &entry.history);
        let gone = chosen(&current, &entry.id, f)?;
        rows.push(row(&entry.id, "history", gone.len()));
        if !gone.is_empty() && !dry_run {
            let generation = entry.generation + 1;
            let name = format!("history-{generation}.db");
            let to = current.with_file_name(&name);
            rewrite(&current, &to, &gone)?;
            let held = history::holding(&to)?;
            entry.history = format!("{}/{name}", entry.id);
            entry.generation = generation;
            entry.history_size = size_of(&to);
            entry.history_md5 = crate::base::hash::md5_file(&to).unwrap_or_default();
            entry.messages = held.messages;
            entry.deleted = held.deleted;
            // the fingerprints now name a profile this history no longer is: the next backup builds it anew
            entry.fingerprint.clear();
            entry.content.clear();
            removals.push(current);
        }
        tokens.extend(gone.iter().map(|g| g.1));
    }
    let mut older = 0;
    for kept in &mut entry.schema_changes {
        let path = manifest::path_in(dir, &kept.path);
        let gone = chosen(&path, &entry.id, f)?;
        older += gone.len();
        if !gone.is_empty() && !dry_run {
            let part = path.with_extension("db.part");
            rewrite(&path, &part, &gone)?;
            fs::rename(&part, &path).at(&path)?;
            kept.size = size_of(&path);
            kept.md5 = crate::base::hash::md5_file(&path).unwrap_or_default();
        }
        tokens.extend(gone.iter().map(|g| g.1));
    }
    if !entry.schema_changes.is_empty() {
        rows.push(row(&entry.id, "older histories", older));
    }
    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut entry.files)
        .into_iter()
        .partition(|file| file.token.as_i64().is_some_and(|t| tokens.contains(&t)));
    rows.push(row(&entry.id, "files", gone.len()));
    if dry_run {
        entry.files = gone.into_iter().chain(kept).collect();
    } else {
        entry.files = kept;
        removals.extend(gone.iter().map(|file| manifest::path_in(dir, &file.path)));
    }
    Ok(tokens)
}

/// The records of `tokens` out of the deletion journal of the cache (it has no text; spec 013).
fn forget_in_journal(path: &Path, tokens: &HashSet<i64>, dry_run: bool) -> Result<usize> {
    if !path.is_file() {
        return Ok(0);
    }
    let con = Connection::open(path)?;
    let list: Vec<String> = tokens.iter().map(i64::to_string).collect();
    let cond = format!("token in ({})", list.join(","));
    let n: i64 = con.query_row(&format!("select count(*) from deleted where {cond}"), [], |r| r.get(0))?;
    if !dry_run && n > 0 {
        con.execute_batch(&format!("PRAGMA secure_delete = ON; delete from deleted where {cond}; VACUUM"))?;
    }
    Ok(usize::try_from(n).unwrap_or(0))
}
