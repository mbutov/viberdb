//! Where the data is and the history the commands read. The cache is synced first and only then opened:
//! `Ctx::ready` gives a path (no connection), `Ctx::open` opens it - a sync never runs while this process
//! has the cache open (013, Assumptions).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::backup;
use crate::base::error::{Result, fail};
use crate::history::{Attachments, Data};
use crate::out::Sink;
use crate::store::decrypt::{Decrypted, decrypt};
use crate::store::profile::{Account, Profile};
use crate::viber::schema;

/// Which history a command reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum At {
    /// the cache of an account of a Viber profile, synced first
    Live,
    /// a decrypted copy (`--plain FILE`)
    Plain(PathBuf),
    /// a backup copy (`--backup DIR`, absolute)
    Backup(PathBuf),
}

/// The global options of the source.
#[derive(Clone, Debug)]
pub struct SourceSpec {
    pub at: At,
    pub profile: Option<String>,
    /// the account of a profile or a backup copy; with --plain the owner's phone
    pub account: Option<String>,
    pub machine_id: Option<String>,
    pub user: Option<String>,
    /// --key as given; checked when a history is opened
    pub key: Option<String>,
    pub downloads: Option<String>,
    pub refresh: bool,
    /// print the phones of people outside the owner's address book too (spec 005 FR-019)
    pub phones: bool,
}

impl SourceSpec {
    /// The global options that name this source again, for another viberdb process (the tool `web` of the MCP
    /// server); `--refresh` was done once and `--phones` is the web interface's own.
    pub fn args(&self) -> Vec<std::ffi::OsString> {
        let mut a: Vec<std::ffi::OsString> = Vec::new();
        match &self.at {
            At::Live => {}
            At::Plain(p) => a.extend(["--plain".into(), p.into()]),
            At::Backup(d) => a.extend(["--backup".into(), d.into()]),
        }
        let options = [
            ("--profile", &self.profile),
            ("--account", &self.account),
            ("--machine-id", &self.machine_id),
            ("--user", &self.user),
            ("--key", &self.key),
            ("--downloads", &self.downloads),
        ];
        for (name, value) in options {
            if let Some(v) = value {
                a.extend([name.into(), v.into()]);
            }
        }
        a
    }
}

/// How many steps of the SQLite machine go between two looks at the cancel flag of a call.
const CANCEL_CHECK_STEPS: std::ffi::c_int = 10_000;

/// What every command gets.
pub struct Ctx {
    pub source: SourceSpec,
    /// the cancel flag of a call (the MCP server, the web interface): a query of the history it opens stops
    /// once the flag is set
    pub cancel: Option<Arc<AtomicBool>>,
}

/// The account of a profile whose cache was synced.
pub struct Live {
    pub profile: Profile,
    pub account: Account,
    pub decrypted: Decrypted,
}

/// Where a history comes from.
pub enum Origin {
    Live(Box<Live>),
    Plain,
    Backup { dir: PathBuf, entry: Box<backup::manifest::AccountEntry> },
}

/// A history ready to be opened: synced, not opened yet.
pub struct Ready {
    pub db: PathBuf,
    /// the phone of the owner (the contact of "me")
    pub owner: Option<String>,
    pub origin: Origin,
}

/// The opened history with what it came from.
pub struct Opened {
    pub data: Data,
    pub db: PathBuf,
    pub origin: Origin,
}

impl Opened {
    /// Where the files of messages are: next to the profile, in the backup copy; None for a plain copy.
    pub fn attachments(&self) -> Option<Attachments> {
        match &self.origin {
            Origin::Live(l) => {
                Some(Attachments::with_dirs(l.profile.downloads_dirs(), l.account.dir.join("Thumbnails")))
            }
            Origin::Backup { dir, entry } => {
                Some(Attachments::in_copy(backup::manifest::message_files(dir, &entry.files)))
            }
            Origin::Plain => None,
        }
    }
}

impl Ctx {
    pub fn profile(&self) -> Result<Profile> {
        let s = &self.source;
        Profile::new(s.profile.as_deref(), s.machine_id.as_deref(), s.user.as_deref(), s.downloads.as_deref())
    }

    /// The account of the profile (--account, else the default one).
    pub fn account(&self, profile: &Profile) -> Result<Account> {
        profile.account(self.source.account.as_deref())
    }

    /// --key as given, checked: hex digits only, an even number of them.
    pub fn key(&self) -> Result<Option<&str>> {
        match self.source.key.as_deref().filter(|k| !k.is_empty()) {
            None => Ok(None),
            Some(k) if k.len().is_multiple_of(2) && k.chars().all(|c| c.is_ascii_hexdigit()) => Ok(Some(k)),
            Some(_) => fail("--key must be a hex string with an even number of digits"),
        }
    }

    /// The history to read: a backup copy, a plain copy, or the cache of the account synced first. A
    /// warning of a stale cache goes to the sink.
    pub fn ready(&self, sink: &mut dyn Sink) -> Result<Ready> {
        let key = self.key()?;
        let s = &self.source;
        match &s.at {
            At::Backup(dir) => {
                let (db, entry) = backup::open(dir, s.account.as_deref())?;
                Ok(Ready {
                    db,
                    owner: Some(entry.id.clone()),
                    origin: Origin::Backup { dir: dir.clone(), entry: Box::new(entry) },
                })
            }
            // the owner of a plain copy is the contact with the --account phone (default: contact 1)
            At::Plain(path) => Ok(Ready {
                db: path.clone(),
                owner: s.account.as_deref().map(|a| a.trim_start_matches('+').to_string()),
                origin: Origin::Plain,
            }),
            At::Live => {
                let profile = self.profile()?;
                let account = self.account(&profile)?;
                let decrypted = decrypt(&profile, &account, key, s.refresh)?;
                if let Some(w) = decrypted.lag() {
                    sink.note(&w);
                }
                let db = decrypted.path().to_path_buf();
                Ok(Ready {
                    db,
                    owner: Some(account.id.clone()),
                    origin: Origin::Live(Box::new(Live { profile, account, decrypted })),
                })
            }
        }
    }

    /// The history, opened after `ready`.
    pub fn open(&self, sink: &mut dyn Sink) -> Result<Opened> {
        let r = self.ready(sink)?;
        let mut data = Data::open(&r.db, r.owner.as_deref())?.with_phones(self.source.phones);
        if let Some(flag) = &self.cancel {
            // SQLite looks at the flag every few thousand steps of a query and stops it with "interrupted"
            let flag = flag.clone();
            data.con.progress_handler(CANCEL_CHECK_STEPS, Some(move || flag.load(Ordering::Relaxed)))?;
        }
        let version = schema::version_text(&data.con, "main");
        if version.as_deref().and_then(schema::number).is_some_and(|n| n > schema::newest()) {
            sink.note(&format!(
                "viberdb: the database has schema {}, newer than this viberdb knows: something may be read wrong or \
                 left out; run `viberdb upgrade`",
                version.unwrap_or_default()
            ));
        }
        Ok(Opened { data, db: r.db, origin: r.origin })
    }

    /// The plain copy, if the source is one.
    pub fn plain(&self) -> Option<&Path> {
        match &self.source.at {
            At::Plain(p) => Some(p),
            _ => None,
        }
    }
}
