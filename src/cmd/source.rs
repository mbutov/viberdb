//! Where the data is: the global options of the commands that read a history, and the history they open.

use std::path::{Path, PathBuf};

use clap::Args;

use crate::backup;
use crate::base::error::{Result, fail};
use crate::base::paths::{self, abspath};
use crate::history::{Attachments, Data};
use crate::out::Sink;
use crate::store::decrypt::{Decrypted, decrypt};
use crate::store::profile::{Account, Profile};

#[derive(Args)]
#[command(next_help_heading = "where the data is")]
pub struct Source {
    /// Viber profile directory or its copy (default: ~/.ViberPC, on macOS ~/Library/Application Support/ViberPC)
    #[arg(long, value_name = "DIR", global = true)]
    pub profile: Option<String>,
    /// account (phone number directory) if the profile has several; with --plain: the owner's phone
    #[arg(long, value_name = "PHONE", global = true)]
    pub account: Option<String>,
    /// machine id of the machine the profile comes from (default: <profile>/machine-id, then this machine's:
    /// /etc/machine-id, on macOS IOPlatformUUID)
    #[arg(long, value_name = "ID|FILE", global = true)]
    pub machine_id: Option<String>,
    /// OS user of the profile owner (older key scheme)
    #[arg(long, value_name = "NAME", global = true)]
    pub user: Option<String>,
    /// raw hexkey (hex digits), tried before the key schemes
    #[arg(long, value_name = "HEX", global = true)]
    pub key: Option<String>,
    /// folder with files received in Viber (default: <profile>/ViberDownloads, ~/Documents/ViberDownloads)
    #[arg(long, value_name = "DIR", global = true)]
    pub downloads: Option<String>,
    /// use an already decrypted copy, no profile needed
    #[arg(long, value_name = "FILE", global = true)]
    pub plain: Option<String>,
    /// read a backup copy made by `viberdb backup DIR`, no profile needed
    #[arg(long, value_name = "DIR", global = true)]
    pub backup: Option<String>,
    /// build the cache of the account anew instead of syncing it page by page
    #[arg(long, global = true)]
    pub refresh: bool,
}

/// The opened data with what it came from; profile, account and decrypted are None for --plain and
/// --backup.
pub struct Opened {
    pub data: Data,
    pub profile: Option<Profile>,
    pub account: Option<Account>,
    pub path: PathBuf,
    pub decrypted: Option<Decrypted>,
    /// --backup: the directory and the account of the copy
    pub backup: Option<(PathBuf, backup::manifest::AccountEntry)>,
}

impl Opened {
    /// Where the files of messages are: next to the profile, in the backup copy; None for a plain copy.
    pub fn attachments(&self) -> Option<Attachments> {
        match (&self.profile, &self.account, &self.backup) {
            (Some(prof), Some(acc), _) => {
                Some(Attachments::with_dirs(prof.downloads_dirs(), acc.dir.join("Thumbnails")))
            }
            (_, _, Some((dir, entry))) => {
                Some(Attachments::in_copy(backup::manifest::message_files(dir, &entry.files)))
            }
            _ => None,
        }
    }
}

impl Source {
    pub fn profile(&self) -> Result<Profile> {
        Profile::new(
            self.profile.as_deref(),
            self.machine_id.as_deref(),
            self.user.as_deref(),
            self.downloads.as_deref(),
        )
    }

    /// --key as given, checked: hex digits only, an even number of them.
    pub fn key(&self) -> Result<Option<&str>> {
        match self.key.as_deref().filter(|k| !k.is_empty()) {
            None => Ok(None),
            Some(k) if k.len().is_multiple_of(2) && k.chars().all(|c| c.is_ascii_hexdigit()) => Ok(Some(k)),
            Some(_) => fail("--key must be a hex string with an even number of digits"),
        }
    }

    /// The history: the --plain copy, or the cache of the account synced first (the connection to the cache
    /// is opened only after the sync). A warning of a stale cache goes to the sink.
    pub fn open(&self, sink: &mut dyn Sink) -> Result<Opened> {
        let key = self.key()?;
        if let Some(dir) = self.backup_dir()? {
            let (path, entry) = backup::open(&dir, self.account.as_deref())?;
            let data = Data::open(&path, Some(&entry.id))?;
            return Ok(Opened {
                data,
                profile: None,
                account: None,
                path,
                decrypted: None,
                backup: Some((dir, entry)),
            });
        }
        if let Some(plain) = &self.plain {
            // the owner of a plain copy is the contact with the --account phone (default: contact 1)
            let owner = self.account.as_deref().map(|a| a.trim_start_matches('+'));
            let data = Data::open(Path::new(plain), owner)?;
            return Ok(Opened {
                data,
                profile: None,
                account: None,
                path: PathBuf::from(plain),
                decrypted: None,
                backup: None,
            });
        }
        let prof = self.profile()?;
        let acc = prof.account(self.account.as_deref())?;
        let d = decrypt(&prof, &acc, key, self.refresh)?;
        if let Some(w) = d.lag() {
            sink.note(&w);
        }
        let data = Data::open(d.path(), Some(&acc.id))?;
        let path = d.path().to_path_buf();
        Ok(Opened { data, profile: Some(prof), account: Some(acc), path, decrypted: Some(d), backup: None })
    }

    /// --backup DIR, absolute; refused together with --plain.
    pub fn backup_dir(&self) -> Result<Option<PathBuf>> {
        match (&self.backup, &self.plain) {
            (Some(_), Some(_)) => fail("--backup and --plain cannot be used together"),
            (Some(b), None) => Ok(Some(abspath(paths::expand_user(b)))),
            _ => Ok(None),
        }
    }
}
