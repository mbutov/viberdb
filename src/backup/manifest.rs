//! The manifest of a backup copy (spec 002, data-model.md): `<DIR>/viberdb-backup.json`, and the
//! description `<DIR>/README.txt`. The manifest is also the mark of a backup directory; it is replaced in
//! one rename, which commits a run of `backup` (research R1).

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::base::error::{IoContext, Result, fail};
use crate::base::paths;
use crate::history::CopyFiles;
use crate::viber::readme;

/// The manifest file in DIR.
pub const FILE: &str = "viberdb-backup.json";
/// The description in DIR.
pub const README: &str = "README.txt";
/// The lock of a run in DIR (holds no data).
pub const LOCK: &str = ".viberdb-backup.lock";
/// Version of the manifest format.
pub const FORMAT: i64 = 1;

/// The whole manifest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub format: i64,
    /// the viberdb that changed the copy last
    pub viberdb: String,
    pub created: String,
    pub updated: String,
    pub machine: String,
    pub platform: String,
    pub accounts: Vec<AccountEntry>,
}

/// One account of the copy.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccountEntry {
    pub id: String,
    pub nick: String,
    pub default: bool,
    /// the account was in the profile when the copy changed last (FR-027)
    pub in_profile: bool,
    /// the history, relative to DIR ("" before the first one is written)
    pub history: String,
    pub generation: u64,
    pub history_size: u64,
    pub history_md5: String,
    /// the rules of backup::history the history was built with
    pub history_format: i64,
    /// the pages of the profile the history was built from (cache::fingerprint)
    pub fingerprint: String,
    /// what the history shows of that profile (Data::content_fingerprint): pages that change without it
    /// (read marks, statuses, settings) do not rewrite the history (#191)
    pub content: String,
    /// local time of the state of the profile
    pub state: String,
    pub viber_version: Option<String>,
    /// the schema of the history
    pub schema_version: Option<i64>,
    /// the schema of the profile when the copy changed last
    pub profile_schema_version: Option<i64>,
    pub key_scheme: String,
    pub messages: i64,
    pub deleted: i64,
    pub schema_changes: Vec<Kept>,
    pub unsupported: Vec<Kept>,
    pub files: Vec<FileEntry>,
    /// the sources added with `backup --add` (spec 004): `<path>|<size>|<mtime>` of the history taken
    /// from each, so that the same source again changes nothing (FR-015)
    pub sources: Vec<String>,
    /// the chat filter the history was built under (spec 021, `ChatFilter::describe`); empty for none, and then
    /// not written
    pub filter: String,
    /// the keys (`<key>|<kind>`) of files `forget --files-only` removed: never copied again (spec 021 FR-011);
    /// not written when empty
    pub dropped_files: Vec<String>,
}

/// A history kept as it was: the one before a change of the schema (`from` -> `to`), or the profile in a
/// schema viberdb does not know (`from` is that schema, no `to`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub time: String,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub path: String,
    pub size: u64,
    pub md5: String,
    /// of a profile in an unknown schema: its pages (cache::fingerprint), not to save it twice
    pub fingerprint: String,
}

/// A file of the copy: a file or thumbnail of a message, or an avatar.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileEntry {
    /// relative to DIR, with /
    pub path: String,
    /// file, thumbnail, avatar
    pub kind: String,
    /// the key of the message (history::message_key), contact-<id> or chat-<id> for an avatar
    pub key: String,
    /// the token of the message (null for avatars)
    pub token: Value,
    /// the original name: fileInfo.FileName, else the name of the source file
    pub name: String,
    pub size: u64,
    pub md5: String,
    /// where it came from on the machine, its size and mtime (ns) then
    pub source: String,
    pub source_size: u64,
    pub source_mtime: i64,
    pub added: String,
}

fn text(v: &Value, k: &str) -> String {
    v.get(k).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn num(v: &Value, k: &str) -> u64 {
    v.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn int(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

impl Kept {
    fn to_json(&self, change: bool) -> Value {
        let mut m = Map::new();
        m.insert("time".into(), self.time.clone().into());
        if change {
            m.insert("from".into(), self.from.into());
            m.insert("to".into(), self.to.into());
            m.insert("previous".into(), self.path.clone().into());
        } else {
            m.insert("schema".into(), self.from.into());
            m.insert("path".into(), self.path.clone().into());
            m.insert("fingerprint".into(), self.fingerprint.clone().into());
        }
        m.insert("size".into(), self.size.into());
        m.insert("md5".into(), self.md5.clone().into());
        Value::Object(m)
    }

    fn from_json(v: &Value, change: bool) -> Kept {
        let opt = |k: &str| v.get(k).and_then(Value::as_i64);
        Kept {
            time: text(v, "time"),
            from: if change { opt("from") } else { opt("schema") },
            to: if change { opt("to") } else { None },
            path: text(v, if change { "previous" } else { "path" }),
            size: num(v, "size"),
            md5: text(v, "md5"),
            fingerprint: text(v, "fingerprint"),
        }
    }
}

impl FileEntry {
    fn to_json(&self) -> Value {
        json!({
            "path": self.path, "kind": self.kind, "key": self.key, "token": self.token, "name": self.name,
            "size": self.size, "md5": self.md5, "source": self.source, "source_size": self.source_size,
            "source_mtime": self.source_mtime, "added": self.added,
        })
    }

    fn from_json(v: &Value) -> FileEntry {
        FileEntry {
            path: text(v, "path"),
            kind: text(v, "kind"),
            key: text(v, "key"),
            token: v.get("token").cloned().unwrap_or(Value::Null),
            name: text(v, "name"),
            size: num(v, "size"),
            md5: text(v, "md5"),
            source: text(v, "source"),
            source_size: num(v, "source_size"),
            source_mtime: int(v, "source_mtime"),
            added: text(v, "added"),
        }
    }
}

impl AccountEntry {
    pub fn new(id: &str) -> AccountEntry {
        AccountEntry { id: id.to_string(), ..AccountEntry::default() }
    }

    /// The files of the copy that belong to this account, with the histories kept aside.
    pub fn known_paths(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self.files.iter().map(|f| f.path.as_str()).collect();
        out.extend(self.schema_changes.iter().chain(&self.unsupported).map(|k| k.path.as_str()));
        if !self.history.is_empty() {
            out.push(&self.history);
        }
        out
    }

    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("id".into(), self.id.clone().into());
        m.insert("nick".into(), self.nick.clone().into());
        m.insert("default".into(), self.default.into());
        m.insert("in_profile".into(), self.in_profile.into());
        m.insert("history".into(), self.history.clone().into());
        m.insert("generation".into(), self.generation.into());
        m.insert("history_size".into(), self.history_size.into());
        m.insert("history_md5".into(), self.history_md5.clone().into());
        m.insert("history_format".into(), self.history_format.into());
        m.insert("fingerprint".into(), self.fingerprint.clone().into());
        m.insert("content".into(), self.content.clone().into());
        m.insert("state".into(), self.state.clone().into());
        m.insert("viber_version".into(), self.viber_version.clone().into());
        m.insert("schema_version".into(), self.schema_version.into());
        m.insert("profile_schema_version".into(), self.profile_schema_version.into());
        m.insert("key_scheme".into(), self.key_scheme.clone().into());
        m.insert("messages".into(), self.messages.into());
        m.insert("deleted".into(), self.deleted.into());
        m.insert("schema_changes".into(), self.schema_changes.iter().map(|k| k.to_json(true)).collect());
        m.insert("unsupported".into(), self.unsupported.iter().map(|k| k.to_json(false)).collect());
        m.insert("files".into(), self.files.iter().map(FileEntry::to_json).collect());
        m.insert("sources".into(), self.sources.iter().map(|s| Value::from(s.clone())).collect());
        if !self.filter.is_empty() {
            m.insert("filter".into(), self.filter.clone().into());
        }
        if !self.dropped_files.is_empty() {
            m.insert("dropped_files".into(), self.dropped_files.iter().map(|s| Value::from(s.clone())).collect());
        }
        Value::Object(m)
    }

    fn from_json(v: &Value) -> AccountEntry {
        let list = |k: &str| v.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
        AccountEntry {
            id: text(v, "id"),
            nick: text(v, "nick"),
            default: v.get("default").and_then(Value::as_bool).unwrap_or(false),
            in_profile: v.get("in_profile").and_then(Value::as_bool).unwrap_or(false),
            history: text(v, "history"),
            generation: num(v, "generation"),
            history_size: num(v, "history_size"),
            history_md5: text(v, "history_md5"),
            history_format: int(v, "history_format"),
            fingerprint: text(v, "fingerprint"),
            content: text(v, "content"),
            state: text(v, "state"),
            viber_version: v.get("viber_version").and_then(Value::as_str).map(str::to_string),
            schema_version: v.get("schema_version").and_then(Value::as_i64),
            profile_schema_version: v.get("profile_schema_version").and_then(Value::as_i64),
            key_scheme: text(v, "key_scheme"),
            messages: int(v, "messages"),
            deleted: int(v, "deleted"),
            schema_changes: list("schema_changes").iter().map(|k| Kept::from_json(k, true)).collect(),
            unsupported: list("unsupported").iter().map(|k| Kept::from_json(k, false)).collect(),
            files: list("files").iter().map(FileEntry::from_json).collect(),
            sources: list("sources").iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
            filter: text(v, "filter"),
            dropped_files: list("dropped_files").iter().filter_map(|s| s.as_str().map(str::to_string)).collect(),
        }
    }
}

impl Manifest {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        m.insert("format".into(), self.format.into());
        m.insert("viberdb".into(), self.viberdb.clone().into());
        m.insert("created".into(), self.created.clone().into());
        m.insert("updated".into(), self.updated.clone().into());
        m.insert("machine".into(), self.machine.clone().into());
        m.insert("platform".into(), self.platform.clone().into());
        m.insert("accounts".into(), self.accounts.iter().map(AccountEntry::to_json).collect());
        Value::Object(m)
    }

    fn from_json(v: &Value) -> Option<Manifest> {
        let format = v.get("format")?.as_i64()?;
        let accounts = v.get("accounts")?.as_array()?.iter().map(AccountEntry::from_json).collect();
        Some(Manifest {
            format,
            viberdb: text(v, "viberdb"),
            created: text(v, "created"),
            updated: text(v, "updated"),
            machine: text(v, "machine"),
            platform: text(v, "platform"),
            accounts,
        })
    }

    pub fn account(&self, id: &str) -> Option<&AccountEntry> {
        self.accounts.iter().find(|a| a.id == id)
    }

    /// The account `--account` names (with or without +), else the default one, else the first.
    pub fn pick(&self, wanted: Option<&str>) -> Result<&AccountEntry> {
        let with_history: Vec<&AccountEntry> = self.accounts.iter().filter(|a| !a.history.is_empty()).collect();
        if let Some(w) = wanted.filter(|w| !w.is_empty()) {
            let w = w.trim_start_matches('+');
            return match with_history.iter().find(|a| a.id == w) {
                Some(a) => Ok(a),
                None => {
                    let known: Vec<&str> = with_history.iter().map(|a| a.id.as_str()).collect();
                    fail(format!("account {w} is not in the backup; it has: {}", known.join(", ")))
                }
            };
        }
        match with_history.iter().find(|a| a.default).or(with_history.first()) {
            Some(a) => Ok(a),
            None => fail("the backup has no history yet"),
        }
    }
}

/// The path of a file of the copy (relative, with /) under DIR.
pub fn path_in(dir: &Path, rel: &str) -> PathBuf {
    rel.split('/').fold(dir.to_path_buf(), |p, part| p.join(part))
}

/// Whether `dir` holds a manifest (is a backup directory).
pub fn exists(dir: &Path) -> bool {
    dir.join(FILE).is_file()
}

/// The manifest of the copy in `dir`.
pub fn load(dir: &Path) -> Result<Manifest> {
    let path = dir.join(FILE);
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return fail(format!("{} is not a viberdb backup: there is no {FILE}", dir.display()));
        }
        Err(e) => return Err(e).at(&path),
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    match Manifest::from_json(&value) {
        Some(m) if m.format <= FORMAT => Ok(m),
        Some(m) => fail(format!(
            "{}: format {} is newer than this viberdb knows; run `viberdb upgrade`",
            path.display(),
            m.format
        )),
        None => fail(format!("{}: not a manifest of a viberdb backup", path.display())),
    }
}

/// Writes the manifest through a new private file and a rename: the commit of a run.
pub fn save(dir: &Path, m: &Manifest) -> Result<u64> {
    let text = crate::base::json::json_pretty(&m.to_json()) + "\n";
    write_private(dir, FILE, text.as_bytes())?;
    Ok(text.len() as u64)
}

/// Writes README.txt when its text differs; returns the bytes written.
pub fn write_readme(dir: &Path) -> Result<u64> {
    let path = dir.join(README);
    let text = description();
    if fs::read_to_string(&path).is_ok_and(|t| t == text) {
        return Ok(0);
    }
    write_private(dir, README, text.as_bytes())?;
    Ok(text.len() as u64)
}

/// `name` in `dir` replaced in one rename by a new file only its owner may read.
pub fn write_private(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    let mut tmp = tempfile::Builder::new().prefix(".viberdb-").suffix(".part").tempfile_in(dir).at(dir)?;
    paths::chmod(tmp.path(), 0o600).at(tmp.path())?;
    tmp.write_all(bytes).at(tmp.path())?;
    tmp.as_file().sync_all().at(tmp.path())?;
    crate::store::cache::persist(tmp.into_temp_path(), &dir.join(name))
}

/// The description of the copy for people who find the directory (SC-007); its lines that name Viber's
/// tables come from `viber::readme`.
fn description() -> String {
    format!(
        "\
viberdb backup of Viber Desktop history
=======================================

This directory is a backup copy made by viberdb (https://mbutov.github.io/viberdb/).
The history is NOT encrypted: keep the directory private.

* viberdb-backup.json - the manifest: accounts, when the copy was updated, from which
  machine and Viber version, every file of the copy with its size and MD5.
* <phone>/history-<N>.db - the history of one account: an ordinary SQLite database.
  The manifest names the current file (\"history\"); there is one unless a run was
  interrupted. Open it with any SQLite program (sqlite3, DB Browser for SQLite), no key
  or password is needed. Tables: see https://mbutov.github.io/viberdb/schema/
  {deleted}
* <phone>/files/ - files and thumbnails of messages, named <date-time UTC>_<token>.
  The original names are in the manifest.
* <phone>/avatars/ - pictures of contacts and chats.
* <phone>/previous/ - the history as it was before Viber changed the database schema.

With viberdb:

    viberdb --backup DIR chats
    viberdb --backup DIR messages \"<chat>\" --last 50
    viberdb --backup DIR search \"<text>\"
    viberdb --backup DIR attachments \"<chat>\" --copy-to ./files
    viberdb backup --check DIR

Without viberdb: sqlite3 <phone>/history-<N>.db, for example
{query}


Резервная копия истории Viber Desktop (viberdb)
==============================================

Этот каталог - резервная копия, сделанная viberdb (https://mbutov.github.io/viberdb/ru/).
История НЕ зашифрована: храните каталог так, чтобы его видели только вы.

* viberdb-backup.json - опись: аккаунты, когда обновлялась копия, с какой машины и
  версии Viber, каждый файл копии с размером и MD5.
* <телефон>/history-<N>.db - история одного аккаунта: обычная база SQLite. Текущий файл
  назван в описи (\"history\"); он один, если запуск не прерывался. Открывается любой
  программой для SQLite (sqlite3, DB Browser for SQLite) без ключа и пароля. Таблицы:
  https://mbutov.github.io/viberdb/ru/schema/
  Сообщения, удалённые в Viber, остаются и отмечены в таблице ViberdbDeleted.
* <телефон>/files/ - файлы и миниатюры сообщений, имя - <дата-время UTC>_<токен>.
  Исходные имена - в описи.
* <телефон>/avatars/ - картинки контактов и чатов.
* <телефон>/previous/ - история до того, как Viber сменил схему базы.

С viberdb - команды выше (viberdb --backup DIR ...). Без viberdb - sqlite3 и запрос выше.
",
        deleted = readme::DELETED,
        query = readme::QUERY
    )
}

/// The avatars of a copy by `contact-<id>` and `chat-<id>` (for `export --backup`).
pub fn avatar_files(dir: &Path, files: &[FileEntry]) -> HashMap<String, PathBuf> {
    // the newest copy of each avatar is the last one the manifest lists
    files.iter().filter(|f| f.kind == "avatar").map(|f| (f.key.clone(), path_in(dir, &f.path))).collect()
}

/// The copies of message files by the key of the message: (file, thumbnail).
pub fn message_files(dir: &Path, files: &[FileEntry]) -> HashMap<String, CopyFiles> {
    let mut copy: HashMap<String, CopyFiles> = HashMap::new();
    for f in files {
        let slot = copy.entry(f.key.clone()).or_default();
        let path = Some(path_in(dir, &f.path));
        match f.kind.as_str() {
            "file" => slot.0 = path,
            "thumbnail" => slot.1 = path,
            _ => {}
        }
    }
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Manifest {
        let mut acc = AccountEntry::new("375000000001");
        acc.history = "375000000001/history-2.db".into();
        acc.generation = 2;
        acc.default = true;
        acc.schema_version = Some(83);
        acc.schema_changes.push(Kept {
            time: "t".into(),
            from: Some(69),
            to: Some(83),
            path: "p".into(),
            size: 1,
            md5: "m".into(),
            ..Kept::default()
        });
        acc.unsupported.push(Kept {
            time: "t".into(),
            from: Some(90),
            to: None,
            path: "u".into(),
            size: 2,
            md5: "n".into(),
            fingerprint: "f".into(),
        });
        acc.files.push(FileEntry {
            path: "375000000001/files/2026-12/x.jpg".into(),
            kind: "file".into(),
            key: "9007199254740993".into(),
            token: json!(9_007_199_254_740_993_i64),
            name: "отчёт.jpg".into(),
            size: 3,
            ..FileEntry::default()
        });
        Manifest { format: FORMAT, viberdb: "0.7.0".into(), accounts: vec![acc], ..Manifest::default() }
    }

    #[test]
    fn the_manifest_round_trips() {
        let d = tempfile::tempdir().unwrap();
        let m = sample();
        save(d.path(), &m).unwrap();
        let back = load(d.path()).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.accounts[0].files[0].token.as_i64(), Some(9_007_199_254_740_993), "no float rounding");
        assert_eq!(back.accounts[0].known_paths().len(), 4);
        assert_eq!(back.pick(None).unwrap().id, "375000000001");
        assert_eq!(back.pick(Some("+375000000001")).unwrap().id, "375000000001");
        assert!(back.pick(Some("1")).is_err());
    }

    #[test]
    fn a_broken_or_missing_manifest_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        assert!(load(d.path()).unwrap_err().to_string().contains("not a viberdb backup"));
        fs::write(d.path().join(FILE), "{").unwrap();
        assert!(load(d.path()).is_err());
        fs::write(d.path().join(FILE), "{\"format\": 99, \"accounts\": []}").unwrap();
        assert!(load(d.path()).unwrap_err().to_string().contains("viberdb upgrade"));
    }

    #[test]
    fn the_readme_is_written_once() {
        let d = tempfile::tempdir().unwrap();
        assert!(write_readme(d.path()).unwrap() > 0);
        assert_eq!(write_readme(d.path()).unwrap(), 0);
        let names: Vec<_> = fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["README.txt"], "no temporary files stay");
    }

    #[test]
    fn the_readme_is_the_same_text() {
        use sha2::{Digest, Sha256};
        // the README.txt of every copy made so far (3159 bytes): a change rewrites the file in every copy
        let text = description();
        assert_eq!(text.len(), 3159);
        let sha = crate::base::hash::hex(&Sha256::digest(text.as_bytes()));
        assert_eq!(sha, "ca9cea9f469d4084283c10e9dc29d7a27a4573346832d9027b4242326bbbe9d0");
    }
}
