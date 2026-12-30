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
use super::manifest::{self, AccountEntry, FileEntry, Kept};
use super::{Outcome, history, lock, size_of};
use crate::base::error::{Result, fail};
use crate::base::paths::show;
use crate::history::{Data, Query};
use crate::viber::schema::newest;

mod rewrite;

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
    /// the keys of the chosen messages without a token (0): their files are told by them
    keys: HashSet<String>,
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
            if token == 0 {
                out.keys.insert(m.key());
            }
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
    let mut run = Run { dir, f, dry_run, rows: Vec::new(), notes: Vec::new(), removals: Vec::new(), changed: false };
    let mut unread = false;
    for entry in m.accounts.iter_mut().filter(|e| f.takes(e)) {
        super::in_place::roll_back(dir, entry);
        let gone = run.account(entry)?;
        if !gone.tokens.is_empty() && !f.files_only {
            let journal = cache_dir.join(format!("{}.deleted.db", entry.id));
            let n = forget_in_journal(&journal, &gone.tokens, dry_run)?;
            run.rows.push(row(&entry.id, "journal", n));
        }
        run.tell(entry, &gone);
        unread |= gone.unread;
    }
    if !dry_run && run.changed {
        manifest::save(dir, &m)?;
    }
    let left = run.remove_files();
    let Run { rows, mut notes, .. } = run;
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
    Ok(Outcome { rows, notes, failed: unread || left, lagging: false })
}

/// Whether the history of `e` records the source of a message (spec 021 FR-012).
fn records_sources(dir: &Path, e: &AccountEntry) -> bool {
    crate::base::sqlite::open_ro(&manifest::path_in(dir, &e.history))
        .and_then(|con| crate::viber::schema::has_column(&con, "main", "ViberdbOrigin", "Source"))
        .unwrap_or(false)
}

/// What left an account of the copy.
#[derive(Default)]
struct Gone {
    tokens: HashSet<i64>,
    /// of messages without a token
    keys: HashSet<String>,
    /// the chats that left the current history whole, and how many of them the chat filter of the config still
    /// takes (FR-013)
    emptied: HashSet<i64>,
    back: usize,
    /// replies and pins that lost the text of a forgotten message
    quotes: usize,
    /// databases of an unknown schema kept aside, which viberdb cannot rewrite
    unread: bool,
}

impl Gone {
    fn add(&mut self, c: &Choice) {
        self.tokens.extend(c.gone.iter().map(|g| g.1).filter(|t| *t != 0));
        self.keys.extend(c.keys.iter().cloned());
    }

    /// Whether the file is of a forgotten message.
    fn has(&self, file: &FileEntry) -> bool {
        file.token.as_i64().is_some_and(|t| t != 0 && self.tokens.contains(&t)) || self.keys.contains(&file.key)
    }
}

/// A run of `forget` over the accounts of the copy.
struct Run<'a> {
    dir: &'a Path,
    f: &'a Filter<'a>,
    dry_run: bool,
    rows: Vec<Map<String, Value>>,
    notes: Vec<String>,
    /// removed after the manifest that no longer names them is saved
    removals: Vec<PathBuf>,
    /// the manifest changed
    changed: bool,
}

impl Run<'_> {
    /// The account `entry`: its histories and files.
    fn account(&mut self, entry: &mut AccountEntry) -> Result<Gone> {
        let mut gone = Gone::default();
        if !entry.history.is_empty() {
            let current = manifest::path_in(self.dir, &entry.history);
            let choice = chosen(&current, &entry.id, self.f)?;
            gone.add(&choice);
            if self.f.files_only {
                self.drop_files(entry, &gone);
                return Ok(gone);
            }
            self.rows.push(row(&entry.id, "history", choice.gone.len()));
            if !choice.emptied.is_empty() {
                self.rows.push(row(&entry.id, "chats", choice.emptied.len()));
                let skipped = self.f.config.skipped(&Data::open(&current, Some(&entry.id))?, true, |_| ())?;
                gone.back = choice.emptied.iter().filter(|c| !skipped.contains(c)).count();
            }
            if (!choice.gone.is_empty() || !choice.emptied.is_empty()) && !self.dry_run {
                gone.quotes = rewrite_current(entry, &current, &choice)?;
                self.removals.push(current);
                self.changed = true;
            }
            gone.emptied = choice.emptied;
        }
        if !entry.schema_changes.is_empty() {
            let older = self.older(&entry.id, &mut entry.schema_changes, &mut gone)?;
            self.rows.push(row(&entry.id, "older histories", older));
        }
        // a schema that was unknown when the database was kept aside may be known by now
        let (mut known, unknown): (Vec<Kept>, Vec<Kept>) =
            std::mem::take(&mut entry.unsupported).into_iter().partition(|k| k.from.is_some_and(|s| s <= newest()));
        if !known.is_empty() {
            let n = self.older(&entry.id, &mut known, &mut gone)?;
            self.rows.push(row(&entry.id, "databases kept aside", n));
        }
        gone.unread = !unknown.is_empty();
        entry.unsupported = known.into_iter().chain(unknown).collect();
        self.files(entry, &gone);
        Ok(gone)
    }

    /// The histories kept aside: each is rewritten under a new name; how many messages leave them.
    fn older(&mut self, account: &str, kept: &mut [Kept], gone: &mut Gone) -> Result<usize> {
        let mut n = 0;
        for k in kept {
            let path = manifest::path_in(self.dir, &k.path);
            let choice = chosen(&path, account, self.f)?;
            n += choice.gone.len();
            gone.add(&choice);
            if self.dry_run || (choice.gone.is_empty() && choice.emptied.is_empty()) {
                continue;
            }
            let to = rewrite::free_name(&path);
            rewrite::rewrite(&path, &to, &choice)?;
            let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            k.path = format!("{}/{name}", k.path.rsplit_once('/').map_or("", |p| p.0));
            k.size = size_of(&to);
            k.md5 = crate::base::hash::md5_file(&to).unwrap_or_default();
            self.removals.push(path);
            self.changed = true;
        }
        Ok(n)
    }

    /// The files of the messages, and the icons of the chats that left (spec 021 FR-010).
    fn files(&mut self, entry: &mut AccountEntry, gone: &Gone) {
        let icons: HashSet<String> = gone.emptied.iter().map(|c| format!("chat-{c}")).collect();
        let leaves = |file: &FileEntry| gone.has(file) || (file.kind == "avatar" && icons.contains(&file.key));
        self.rows.push(row(&entry.id, "files", entry.files.iter().filter(|file| leaves(file)).count()));
        if self.dry_run {
            return;
        }
        let (out, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut entry.files).into_iter().partition(leaves);
        self.changed |= !out.is_empty();
        self.removals.extend(out.iter().map(|file| manifest::path_in(self.dir, &file.path)));
        entry.files = kept;
    }

    /// `--files-only` (spec 021 FR-011): the copied files and thumbnails of the messages leave the copy and are
    /// written down, so that `backup` does not copy them again; the messages stay.
    fn drop_files(&mut self, entry: &mut AccountEntry, gone: &Gone) {
        let leaves = |file: &FileEntry| (file.kind == "file" || file.kind == "thumbnail") && gone.has(file);
        self.rows.push(row(&entry.id, "files", entry.files.iter().filter(|file| leaves(file)).count()));
        if self.dry_run {
            return;
        }
        let (out, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut entry.files).into_iter().partition(leaves);
        // a file still used by a message that stays (the same path) is kept
        let used: HashSet<&str> = kept.iter().map(|file| file.path.as_str()).collect();
        for file in &out {
            let key = format!("{}|{}", file.key, file.kind);
            if !entry.dropped_files.contains(&key) {
                entry.dropped_files.push(key);
            }
            if !used.contains(file.path.as_str()) {
                self.removals.push(manifest::path_in(self.dir, &file.path));
            }
        }
        self.changed |= !out.is_empty();
        entry.files = kept;
    }

    /// The lines about what comes back and what could not be forgotten.
    fn tell(&mut self, entry: &AccountEntry, gone: &Gone) {
        let id = &entry.id;
        if gone.back > 0 {
            let left = if self.dry_run { "would leave" } else { "left" };
            self.notes.push(format!(
                "viberdb: account {id}: {} chats {left} the copy that the chat filter still takes: the next \
                 `backup` brings back what Viber has of them; name them in `[backup] exclude` to keep them out",
                gone.back
            ));
        }
        if gone.quotes > 0 {
            self.notes.push(format!(
                "viberdb: account {id}: the text left {} replies and pins that repeat a forgotten message; the next \
                 `backup` brings it back with those Viber still has",
                gone.quotes
            ));
        }
        for k in entry.unsupported.iter().filter(|k| gone.unread && k.from.is_none_or(|s| s > newest())) {
            self.notes.push(format!(
                "viberdb: {}: a database of an unknown schema kept aside, nothing was forgotten in it; delete the \
                 file, or run `viberdb upgrade` and `forget` again",
                show(&manifest::path_in(self.dir, &k.path))
            ));
        }
    }

    /// Removes what the manifest no longer names; true when a file stayed.
    fn remove_files(&mut self) -> bool {
        let mut left = false;
        for p in std::mem::take(&mut self.removals) {
            if let Err(e) = fs::remove_file(&p)
                && e.kind() != std::io::ErrorKind::NotFound
            {
                self.notes
                    .push(format!("viberdb: {}: {e}; it stays: delete it, or run `backup --check --repair`", show(&p)));
                left = true;
            }
        }
        left
    }
}

/// The next generation of the current history of `entry` (at `current`) without what `choice` gives up; how many
/// replies and pins lost the text of a chosen message.
fn rewrite_current(entry: &mut AccountEntry, current: &Path, choice: &Choice) -> Result<usize> {
    let generation = entry.generation + 1;
    let name = format!("history-{generation}.db");
    let to = current.with_file_name(&name);
    let quotes = rewrite::rewrite(current, &to, choice)?;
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
    Ok(quotes)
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
        con.execute_batch(&format!(
            "PRAGMA temp_store = MEMORY; PRAGMA secure_delete = ON; delete from deleted where {cond}; VACUUM"
        ))?;
    }
    Ok(usize::try_from(n).unwrap_or(0))
}
