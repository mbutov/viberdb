//! Locating a Viber Desktop profile (~/.ViberPC, ~/Library/Application Support/ViberPC or a copy) and its accounts.

use std::env;
#[cfg(unix)]
use std::ffi::CStr;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::base::error::{Result, fail};
use crate::base::json::{clean, truthy};
use crate::base::paths::{abspath, expand_user, show};
use crate::base::platform;
use crate::base::platform::home;
use crate::base::sqlite;

#[derive(Clone, Debug)]
pub struct Account {
    pub id: String,
    pub nick: String,
    /// Accounts.TimeStamp as stored (an integer in practice); part of the machine-id key. Null for an account
    /// config.db has no record of.
    pub timestamp: Value,
    pub default: bool,
    pub dir: PathBuf,
    pub db: PathBuf,
    pub has_db: bool,
}

impl Account {
    pub fn timestamp_text(&self) -> Option<String> {
        match &self.timestamp {
            Value::Null => None,
            Value::String(s) => Some(s.clone()),
            other => Some(other.to_string()),
        }
    }

    /// The time of activation is known: without it the key of the machine-id scheme cannot be made.
    pub fn activated(&self) -> bool {
        self.timestamp_text().is_some_and(|t| !t.is_empty() && t != "0")
    }

    pub fn to_json(&self) -> Map<String, Value> {
        let v = json!({
            "id": self.id, "nick": self.nick, "timestamp": self.timestamp, "default": self.default,
            "dir": show(&self.dir), "db": show(&self.db), "has_db": self.has_db,
        });
        v.as_object().cloned().unwrap_or_default()
    }
}

/// A .ViberPC directory: config.db and one subdirectory per account (phone number).
pub struct Profile {
    pub path: PathBuf,
    config_db: PathBuf,
    machine_id: Option<String>,
    user: Option<String>,
    downloads: Option<String>,
}

impl Profile {
    pub fn new(
        path: Option<&str>,
        machine_id: Option<&str>,
        user: Option<&str>,
        downloads: Option<&str>,
    ) -> Result<Profile> {
        let p = Profile::unchecked(path, machine_id, user, downloads);
        if !p.config_db.is_file() {
            return fail(format!(
                "no config.db in {} - not a Viber profile directory (use --profile DIR)",
                p.path.display()
            ));
        }
        Ok(p)
    }

    /// The profile at `path` (or the default place) whether or not it is there: `backup --add` works without
    /// a profile on the machine (spec 004 FR-024); reading its accounts fails then.
    pub fn unchecked(
        path: Option<&str>,
        machine_id: Option<&str>,
        user: Option<&str>,
        downloads: Option<&str>,
    ) -> Profile {
        let path = match path.filter(|p| !p.is_empty()) {
            Some(p) => abspath(expand_user(p)),
            None => platform::default_profile(),
        };
        let config_db = path.join("config.db");
        let own = |s: Option<&str>| s.filter(|s| !s.is_empty()).map(str::to_string);
        Profile { path, config_db, machine_id: own(machine_id), user: own(user), downloads: own(downloads) }
    }

    // --- accounts ---------------------------------------------------------------------
    /// The accounts of config.db; when none of them has a viber.db, also those found by their directories (a
    /// config.db made anew or damaged has no record of them; spec 001 FR-019).
    pub fn accounts(&self) -> Result<Vec<Account>> {
        let mut accs = self.recorded()?;
        if !accs.iter().any(|a| a.has_db) {
            let found = self.unrecorded(&accs);
            accs.extend(found);
        }
        Ok(accs)
    }

    /// The directories of the profile named by a phone number, with a viber.db, that `known` does not have.
    fn unrecorded(&self, known: &[Account]) -> Vec<Account> {
        let entries = fs::read_dir(&self.path).into_iter().flatten().flatten();
        let mut out: Vec<Account> = entries
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .filter(|id| !known.iter().any(|a| a.id == *id))
            .map(|id| {
                let dir = self.path.join(&id);
                let db = dir.join("viber.db");
                let (nick, has_db) = (String::new(), db.is_file());
                Account { id, nick, timestamp: Value::Null, default: false, dir, db, has_db }
            })
            .filter(|a| a.has_db)
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        out
    }

    fn recorded(&self) -> Result<Vec<Account>> {
        let con = crate::store::profile_file::open_profile_file(&self.config_db)?;
        let mut st = con.prepare("select ID, NickName, TimeStamp, IsDefault from Accounts")?;
        let mut rows = st.query([])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            let id = sqlite::text(r.get_ref(0)?);
            let dir = self.path.join(&id);
            let db_path = dir.join("viber.db");
            out.push(Account {
                nick: clean(&sqlite::text(r.get_ref(1)?)),
                timestamp: sqlite::json(r.get_ref(2)?),
                default: truthy(&sqlite::json(r.get_ref(3)?)),
                has_db: db_path.is_file(),
                db: db_path,
                dir,
                id,
            });
        }
        Ok(out)
    }

    pub fn account(&self, wanted: Option<&str>) -> Result<Account> {
        let accs: Vec<Account> = self.accounts()?.into_iter().filter(|a| a.has_db).collect();
        if accs.is_empty() {
            return fail(format!("no account with viber.db in {}", self.path.display()));
        }
        if let Some(wanted) = wanted.filter(|w| !w.is_empty()) {
            let w = wanted.trim_start_matches('+');
            // an account asked for by its number may be one config.db has no record of
            let unrecorded = self.unrecorded(&accs);
            return match accs.iter().chain(&unrecorded).find(|a| a.id == w) {
                Some(a) => Ok(a.clone()),
                None => {
                    let known: Vec<&str> = accs.iter().map(|a| a.id.as_str()).collect();
                    fail(format!("account {wanted} not found; known: {}", known.join(", ")))
                }
            };
        }
        Ok(accs.iter().find(|a| a.default).unwrap_or(&accs[0]).clone())
    }

    // --- inputs of the key --------------------------------------------------------------
    /// Login name of the profile owner: --user, the owner of the directory, $USER.
    pub fn owner(&self) -> String {
        if let Some(u) = &self.user {
            return u.clone();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if let Some(name) = fs::metadata(&self.path).ok().and_then(|m| user_name(m.uid())) {
                return name;
            }
        }
        env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).unwrap_or_default()
    }

    /// --machine-id (value or file), <profile>/machine-id of a copied profile, the id of this machine
    /// (/etc/machine-id, IOPlatformUUID).
    pub fn machine_id(&self) -> String {
        if let Some(v) = &self.machine_id {
            if Path::new(v).is_file() {
                return fs::read_to_string(v).unwrap_or_default().trim().to_string();
            }
            return v.trim().to_string();
        }
        let copied = self.path.join("machine-id");
        if copied.is_file() {
            return fs::read_to_string(&copied).unwrap_or_default().trim().to_string();
        }
        platform::machine_id()
    }

    pub fn machine_id_given(&self) -> bool {
        self.machine_id.is_some()
    }

    pub fn is_copy(&self) -> bool {
        self.path.join("machine-id").is_file()
    }

    pub fn is_default_location(&self) -> bool {
        self.path == platform::default_profile()
    }

    // --- attachments --------------------------------------------------------------------
    /// Where Viber saved received files: --downloads, a ViberDownloads dir of a copy, ~/Documents/ViberDownloads
    /// (and the localized documents folder) for the local profile.
    pub fn downloads_dirs(&self) -> Vec<PathBuf> {
        let mut out = Vec::new();
        if let Some(d) = &self.downloads {
            out.push(abspath(expand_user(d)));
        }
        let parent = self.path.parent().unwrap_or(Path::new("/"));
        let mut candidates = vec![self.path.join("ViberDownloads"), parent.join("Documents").join("ViberDownloads")];
        // the local profile: ~/Documents, and the desktop may have localized it (~/Документы)
        if self.is_default_location() || parent == home() {
            candidates.push(home().join("Documents").join("ViberDownloads"));
            let config = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
            let config = config.unwrap_or_else(|| home().join(".config"));
            if let Some(docs) = xdg_documents(&config, &home()) {
                candidates.push(docs.join("ViberDownloads"));
            }
        }
        for p in candidates {
            if p.is_dir() && !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }
}

/// XDG_DOCUMENTS_DIR from <config>/user-dirs.dirs ("$HOME/Документы" style), None when not set.
pub fn xdg_documents(config: &Path, home: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(config.join("user-dirs.dirs")).ok()?;
    let line = text.lines().map(str::trim).find(|l| l.starts_with("XDG_DOCUMENTS_DIR="))?;
    let value = line["XDG_DOCUMENTS_DIR=".len()..].trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None if value.starts_with('/') => PathBuf::from(value),
        None => return None, // relative paths are not allowed by the spec
    };
    (path != home).then_some(path) // "$HOME/" means the documents folder is disabled
}

/// The login name of a uid, None when the uid has no passwd entry.
#[cfg(unix)]
#[allow(unsafe_code, reason = "getpwuid_r of the C library")]
fn user_name(uid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 16384];
    let mut pwd: libc::passwd = unsafe { std::mem::zeroed() };
    let mut result: *mut libc::passwd = std::ptr::null_mut();
    // SAFETY: getpwuid_r writes into pwd and buf, both outlive the call; result is checked before use.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pwd, buf.as_mut_ptr(), buf.len(), &mut result) };
    if rc != 0 || result.is_null() {
        return None;
    }
    // SAFETY: on success pw_name points to a NUL-terminated string inside buf.
    let name = unsafe { CStr::from_ptr(pwd.pw_name) };
    Some(name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_folder_from_user_dirs() {
        let d = tempfile::tempdir().unwrap();
        let home = Path::new("/home/u");
        assert_eq!(xdg_documents(d.path(), home), None);
        fs::write(
            d.path().join("user-dirs.dirs"),
            "# written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\nXDG_DOCUMENTS_DIR=\"$HOME/Документы\"\n",
        )
        .unwrap();
        assert_eq!(xdg_documents(d.path(), home), Some(PathBuf::from("/home/u/Документы")));
        fs::write(d.path().join("user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"/data/docs\"\n").unwrap();
        assert_eq!(xdg_documents(d.path(), home), Some(PathBuf::from("/data/docs")));
        fs::write(d.path().join("user-dirs.dirs"), "XDG_DOCUMENTS_DIR=\"$HOME/\"\n").unwrap();
        assert_eq!(xdg_documents(d.path(), home), None);
    }
}
