//! `viberdb forget DIR` (spec 020 US2, FR-004, FR-005): chosen messages leave the backup copy - its current
//! and older histories, the files copied for them, the manifest - and the deletion journal of the cache. The
//! histories are rewritten with `secure_delete` and VACUUM, so no byte of the texts stays in them. Spec 021
//! (US4): chats chosen by kind or by the chat filter, a chat whose last message goes leaves with its record,
//! members and icon, messages chosen by their source, and the files alone.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde_json::{Map, Value};

use super::filter::ChatFilter;
use super::manifest::{self, AccountEntry};
use super::{Outcome, history, lock, size_of};
use crate::base::error::{IoContext, Result, fail};
use crate::history::{Data, Query};
use crate::viber::merge as sql;
use crate::viber::schema::Generation;

/// Which messages to forget: all the filters given must hold (at least one is given).
pub struct Filter<'a> {
    /// only this account of the copy; None: every one
    pub account: Option<&'a str>,
    /// chats by id, name, part of a name or phone, as the reading commands take them
    pub chats: &'a [String],
    /// epoch ms
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub tokens: &'a [i64],
    /// only the messages the owner deleted: lost (`me`), or the owner's own deleted for everyone
    pub deleted_by_me: bool,
    /// chats of these kinds (spec 021)
    pub kinds: &'a [String],
    /// the chats the chat filter of the config (`config`) does not take (`--excluded`)
    pub excluded: bool,
    /// messages no profile showed: an added source brought them (`--from-sources`)
    pub from_sources: bool,
    /// messages these sources brought, as given to `backup --add` (absolute paths)
    pub origins: &'a [String],
    /// only the copied files and thumbnails of the chosen messages; the messages stay (`--files-only`)
    pub files_only: bool,
    /// the chat filter of the config: `--excluded`, and the warning about chats it brings back (FR-013)
    pub config: &'a ChatFilter,
}

/// What a history gives up: its chosen messages (EventID, token), and the chats that leave whole, with their
/// record, members and icon: those chosen as chats, and those whose every message is chosen (spec 021 FR-010).
#[derive(Default)]
struct Choice {
    gone: Vec<(i64, i64)>,
    emptied: HashSet<i64>,
}

impl Filter<'_> {
    /// Whether the filter chooses the message `m` of an export, whatever its chat.
    pub fn picks(&self, m: &crate::history::Message) -> bool {
        let ts = m.ts_ms();
        let token = m.token.as_i64().unwrap_or(0);
        let own = m.deleted.as_ref().is_some_and(|d| d.scope == "me" || (d.scope == "everyone" && m.outgoing));
        self.since.is_none_or(|s| ts >= s)
            && self.until.is_none_or(|u| ts < u)
            && (self.tokens.is_empty() || self.tokens.contains(&token))
            && (!self.deleted_by_me || own)
    }
}

impl Filter<'_> {
    fn takes(&self, e: &AccountEntry) -> bool {
        self.account.is_none_or(|a| e.id == a)
    }

    /// A filter on messages, not on whole chats: then a chat leaves only when its last message goes.
    fn by_message(&self) -> bool {
        self.since.is_some()
            || self.until.is_some()
            || !self.tokens.is_empty()
            || self.deleted_by_me
            || self.from_sources
            || !self.origins.is_empty()
    }

    /// The chats of `data` the chat-level selectors choose (all of those given must hold); None without one.
    fn chats_of(&self, data: &Data) -> Result<Option<HashSet<i64>>> {
        let mut sets: Vec<HashSet<i64>> = Vec::new();
        if !self.chats.is_empty() {
            // a chat this history does not have: nothing of it here (`holders` told of one no history has)
            let mut ids = HashSet::new();
            for c in self.chats {
                ids.extend(data.find_chat(c)?.map(|c| c.id));
            }
            sets.push(ids);
        }
        if !self.kinds.is_empty() {
            sets.push(data.chats()?.iter().filter(|c| self.kinds.iter().any(|k| k == c.kind)).map(|c| c.id).collect());
        }
        if self.excluded {
            sets.push(self.config.skipped(data, true, |_| ())?);
        }
        Ok(sets.into_iter().reduce(|a, b| a.intersection(&b).copied().collect()))
    }
}

/// The EventIDs of the messages of the history no profile showed; with `origins`, only those these sources
/// brought (none when the history does not record the source).
fn from_sources(path: &Path, origins: &[String]) -> Result<HashSet<i64>> {
    let con = crate::base::sqlite::open_ro(path)?;
    if !crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Profile")? {
        return Ok(HashSet::new());
    }
    let mut sql = "select EventID from ViberdbOrigin where Profile = 0".to_string();
    if !origins.is_empty() {
        if !crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Source")? {
            return Ok(HashSet::new());
        }
        let list: Vec<String> = origins.iter().map(|o| format!("'{}'", o.replace('\'', "''"))).collect();
        sql += &format!(" and Source in ({})", list.join(", "));
    }
    let mut st = con.prepare(&sql)?;
    let ids = st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// What the history at `path` gives up by the filter.
fn chosen(path: &Path, account: &str, f: &Filter<'_>) -> Result<Choice> {
    let data = Data::open(path, Some(account))?;
    let chats = f.chats_of(&data)?;
    if chats.as_ref().is_some_and(HashSet::is_empty) {
        return Ok(Choice::default());
    }
    let origin = (f.from_sources || !f.origins.is_empty()).then(|| from_sources(path, f.origins)).transpose()?;
    let ids: Option<Vec<i64>> = chats.as_ref().map(|c| c.iter().copied().collect());
    let q = Query { chat_ids: ids.as_deref(), since: f.since, until: f.until, ..Default::default() };
    let mut out = Choice::default();
    let mut per_chat: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    data.messages(&q, |m| {
        let token = m.token.as_i64().unwrap_or(0);
        let own = m.deleted.as_ref().is_some_and(|d| d.scope == "me" || (d.scope == "everyone" && m.outgoing));
        if (f.tokens.is_empty() || f.tokens.contains(&token))
            && (!f.deleted_by_me || own)
            && origin.as_ref().is_none_or(|o| o.contains(&m.event_id))
        {
            out.gone.push((m.event_id, token));
            if let Some(c) = m.chat_id.as_i64() {
                *per_chat.entry(c).or_default() += 1;
            }
        }
        Ok(())
    })?;
    out.emptied = if f.by_message() {
        data.chats()?
            .iter()
            .filter(|c| c.messages > 0 && per_chat.get(&c.id) == Some(&c.messages))
            .map(|c| c.id)
            .collect()
    } else {
        chats.unwrap_or_default()
    };
    Ok(out)
}

/// `path` without the messages of `c`, and without its emptied chats, written as `to` (a new file; `path` stays
/// as it was).
fn rewrite(path: &Path, to: &Path, c: &Choice) -> Result<()> {
    let gone = &c.gone;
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
    for q in sql::forget_sides(&con)? {
        con.execute_batch(&q)?;
    }
    history::remove_chats(&con, &c.emptied)?;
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

/// The accounts of the copy in `dir` (only `account`, if given) that have each of `chats`, in their current or
/// older histories; a name that means several chats of one is an error.
pub fn holders(dir: &Path, account: Option<&str>, chats: &[String]) -> Result<Vec<BTreeSet<String>>> {
    let mut out = vec![BTreeSet::new(); chats.len()];
    if !manifest::exists(dir) {
        return Ok(out);
    }
    let accounts = manifest::load(dir)?.accounts;
    if let Some(a) = account.filter(|a| accounts.iter().all(|e| e.id != *a)) {
        let known: Vec<&str> = accounts.iter().map(|e| e.id.as_str()).collect();
        return fail(format!("account {a} is not in the backup; it has: {}; nothing was removed", known.join(", ")));
    }
    if chats.is_empty() {
        return Ok(out);
    }
    for entry in accounts.iter().filter(|e| account.is_none_or(|a| e.id == a)) {
        let histories = Some(&entry.history).filter(|h| !h.is_empty()).into_iter();
        for path in histories.chain(entry.schema_changes.iter().map(|k| &k.path)) {
            let data = Data::open(&manifest::path_in(dir, path), Some(&entry.id))?;
            for (c, found) in chats.iter().zip(&mut out) {
                if data.find_chat(c)?.is_some() {
                    found.insert(entry.id.clone());
                }
            }
        }
    }
    Ok(out)
}

/// `forget` on the copy in `dir` (and the journals in `cache_dir`); with `dry_run` nothing changes.
pub fn run(dir: &Path, f: &Filter<'_>, dry_run: bool, cache_dir: &Path) -> Result<Outcome> {
    if !manifest::exists(dir) {
        return fail(format!("{}: not a backup copy (no viberdb-backup.json)", dir.display()));
    }
    let _lock = lock(dir)?;
    let mut m = manifest::load(dir)?;
    let (mut rows, mut notes, mut removals) = (Vec::new(), Vec::new(), Vec::new());
    for entry in m.accounts.iter_mut().filter(|e| f.takes(e)) {
        super::in_place::roll_back(dir, entry);
        let (tokens, back) = forget_account(dir, entry, f, dry_run, (&mut rows, &mut removals))?;
        if !tokens.is_empty() && !f.files_only {
            let journal = cache_dir.join(format!("{}.deleted.db", entry.id));
            let n = forget_in_journal(&journal, &tokens, dry_run)?;
            rows.push(row(&entry.id, "journal", n));
        }
        if back > 0 {
            let left = if dry_run { "would leave" } else { "left" };
            notes.push(format!(
                "viberdb: account {}: {back} chats {left} the copy that the chat filter still takes: the next \
                 `backup` brings back what Viber has of them; name them in `[backup] exclude` to keep them out",
                entry.id
            ));
        }
    }
    if !dry_run && (!removals.is_empty() || f.files_only) {
        manifest::save(dir, &m)?;
        for p in removals {
            let _ = fs::remove_file(p);
        }
    }
    if f.tokens.is_empty() && !f.deleted_by_me && !f.files_only {
        notes.push(
            "viberdb: a message that is still in Viber comes back at the next `backup` unless it is deleted there too"
                .to_string(),
        );
    }
    if !f.origins.is_empty()
        && m.accounts.iter().any(|e| f.takes(e) && !e.history.is_empty() && !records_sources(dir, e))
    {
        notes.push(
            "viberdb: this copy does not record which source brought a message (made before viberdb 0.11.0); \
             --from-sources takes every message no profile showed"
                .to_string(),
        );
    }
    Ok(Outcome { rows, notes, failed: false })
}

/// Whether the history of `e` records the source of a message (spec 021 FR-012).
fn records_sources(dir: &Path, e: &AccountEntry) -> bool {
    crate::base::sqlite::open_ro(&manifest::path_in(dir, &e.history))
        .and_then(|con| crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Source"))
        .unwrap_or(false)
}

/// The account `entry` of the copy: its histories and files; the tokens forgotten, and how many chats that left
/// the current history the chat filter of the config still takes (FR-013).
fn forget_account(
    dir: &Path,
    entry: &mut AccountEntry,
    f: &Filter<'_>,
    dry_run: bool,
    (rows, removals): (&mut Vec<Map<String, Value>>, &mut Vec<PathBuf>),
) -> Result<(HashSet<i64>, usize)> {
    let mut tokens = HashSet::new();
    let mut back = 0;
    let mut emptied = HashSet::new();
    if !entry.history.is_empty() {
        let current = manifest::path_in(dir, &entry.history);
        let choice = chosen(&current, &entry.id, f)?;
        tokens.extend(choice.gone.iter().map(|g| g.1));
        if f.files_only {
            return Ok((tokens.clone(), drop_files(dir, entry, &tokens, dry_run, (rows, removals))));
        }
        rows.push(row(&entry.id, "history", choice.gone.len()));
        if !choice.emptied.is_empty() {
            rows.push(row(&entry.id, "chats", choice.emptied.len()));
            let skipped = f.config.skipped(&Data::open(&current, Some(&entry.id))?, true, |_| ())?;
            back = choice.emptied.iter().filter(|c| !skipped.contains(c)).count();
        }
        if (!choice.gone.is_empty() || !choice.emptied.is_empty()) && !dry_run {
            rewrite_current(entry, &current, &choice)?;
            removals.push(current);
        }
        emptied = choice.emptied;
    }
    let mut older = 0;
    for kept in &mut entry.schema_changes {
        let path = manifest::path_in(dir, &kept.path);
        let choice = chosen(&path, &entry.id, f)?;
        older += choice.gone.len();
        if (!choice.gone.is_empty() || !choice.emptied.is_empty()) && !dry_run {
            let part = path.with_extension("db.part");
            rewrite(&path, &part, &choice)?;
            fs::rename(&part, &path).at(&path)?;
            kept.size = size_of(&path);
            kept.md5 = crate::base::hash::md5_file(&path).unwrap_or_default();
        }
        tokens.extend(choice.gone.iter().map(|g| g.1));
    }
    if !entry.schema_changes.is_empty() {
        rows.push(row(&entry.id, "older histories", older));
    }
    // the files of the messages, and the icons of the chats that left (spec 021 FR-010)
    let icons: HashSet<String> = emptied.iter().map(|c| format!("chat-{c}")).collect();
    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut entry.files).into_iter().partition(|file| {
        file.token.as_i64().is_some_and(|t| tokens.contains(&t)) || (file.kind == "avatar" && icons.contains(&file.key))
    });
    rows.push(row(&entry.id, "files", gone.len()));
    if dry_run {
        entry.files = gone.into_iter().chain(kept).collect();
    } else {
        entry.files = kept;
        removals.extend(gone.iter().map(|file| manifest::path_in(dir, &file.path)));
    }
    Ok((tokens, back))
}

/// The next generation of the current history of `entry` (at `current`) without what `choice` gives up.
fn rewrite_current(entry: &mut AccountEntry, current: &Path, choice: &Choice) -> Result<()> {
    let generation = entry.generation + 1;
    let name = format!("history-{generation}.db");
    let to = current.with_file_name(&name);
    rewrite(current, &to, choice)?;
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
    Ok(())
}

/// `--files-only` (spec 021 FR-011): the copied files and thumbnails of the messages `tokens` leave the copy and
/// are written down, so that `backup` does not copy them again; the messages stay. Returns 0 (no chat leaves).
fn drop_files(
    dir: &Path,
    entry: &mut AccountEntry,
    tokens: &HashSet<i64>,
    dry_run: bool,
    (rows, removals): (&mut Vec<Map<String, Value>>, &mut Vec<PathBuf>),
) -> usize {
    let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut entry.files).into_iter().partition(|file| {
        (file.kind == "file" || file.kind == "thumbnail") && file.token.as_i64().is_some_and(|t| tokens.contains(&t))
    });
    rows.push(row(&entry.id, "files", gone.len()));
    // a file still used by a message that stays (the same path) is kept
    let used: HashSet<&str> = kept.iter().map(|file| file.path.as_str()).collect();
    if dry_run {
        entry.files = gone.into_iter().chain(kept).collect();
        return 0;
    }
    for file in &gone {
        let key = format!("{}|{}", file.key, file.kind);
        if !entry.dropped_files.contains(&key) {
            entry.dropped_files.push(key);
        }
        if !used.contains(file.path.as_str()) {
            removals.push(manifest::path_in(dir, &file.path));
        }
    }
    entry.files = kept;
    0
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
