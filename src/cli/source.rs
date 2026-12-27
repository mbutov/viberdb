//! The global options of where the data is, as clap parses them, and the source of the commands.

use clap::Args;

use crate::base::paths::{self, abspath};
use crate::cmd::{At, SourceSpec};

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
    /// also print the phones of people who are not in the owner's address book
    #[arg(long, global = true)]
    pub phones: bool,
}

impl Source {
    /// The source of the commands; --backup and --plain together are refused by `Command::check` first.
    /// No option chose where the data is (the profile of this machine by default).
    pub fn is_default(&self) -> bool {
        [
            &self.profile,
            &self.account,
            &self.machine_id,
            &self.user,
            &self.key,
            &self.downloads,
            &self.plain,
            &self.backup,
        ]
        .iter()
        .all(|o| o.is_none())
    }

    pub fn spec(self) -> SourceSpec {
        let at = match (self.backup, self.plain) {
            (Some(b), _) => At::Backup(abspath(paths::expand_user(&b))),
            (None, Some(p)) => At::Plain(p.into()),
            (None, None) => At::Live,
        };
        SourceSpec {
            at,
            profile: self.profile,
            account: self.account,
            machine_id: self.machine_id,
            user: self.user,
            key: self.key,
            downloads: self.downloads,
            refresh: self.refresh,
            phones: self.phones,
        }
    }
}
