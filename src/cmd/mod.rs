//! The commands. Each is a file with `Params` (clap) and `run(ctx, &params, sink)`: it never prints or
//! exits, its records and notes go to the Sink. The CLI calls `Command::run`; which sources a command takes
//! is `Command::accepts`, nowhere else.

mod attachments;
mod backup;
mod chats;
mod contacts;
mod ctx;
mod decrypt;
mod docs;
mod events;
mod follow;
mod info;
mod install;
mod messages;
mod render;
mod search;
mod sql;
mod watch;

use clap::Subcommand;

use crate::base::error::{Result, fail};
use crate::history::{Data, parse_time};
use crate::out::Sink;

pub use ctx::{At, Ctx, SourceSpec};

/// How a command ended when it did not fail: `Failed` gives exit code 1 after the output (an `info` that
/// could not open the history, a `backup` with a failed account).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Failed,
}

#[derive(Subcommand)]
pub enum Command {
    /// profile, accounts, key scheme, counts
    Info,
    /// sync the decrypted copy in the cache and print its path, or write it into a file
    Decrypt(decrypt::Params),
    /// list chats, newest first
    Chats(chats::Params),
    /// list contacts
    Contacts(contacts::Params),
    /// messages of one chat
    Messages(messages::Params),
    /// find messages whose text, file name, link, shared contact or pin contains TEXT, newest first
    Search(search::Params),
    /// files of a chat: where they are, copy them out
    Attachments(attachments::Params),
    /// run SQL on the decrypted copy (read-only)
    Sql(sql::Params),
    /// follow a running Viber: print new messages, edits, reactions and deletions until stopped
    Watch(watch::Params),
    /// print what Viber recorded after a cursor, then the new cursor (for agents that look from time to time)
    Events(events::Params),
    /// make or update the backup copy of the history in DIR (for cron), or check it
    Backup(backup::Params),
    /// print the documentation for agents (llms.txt) from the binary
    Docs(docs::Params),
    /// copy this binary into ~/.local/bin (or DIR) to run it as `viberdb`, with its files
    Install(install::Params),
    /// replace this binary with the newest release (sha256-checked)
    Upgrade(install::UpgradeParams),
    /// remove the installed command, its files and the cache with the decrypted copies
    Uninstall(install::UninstallParams),
}

/// Which sources a command takes (002 FR-003/FR-004, 013 FR-024): None - taken, Some - why not.
pub struct Accepts {
    /// whether the command reads a history at all (the global options of the source apply)
    pub source: bool,
    pub plain: Option<&'static str>,
    pub backup: Option<&'static str>,
}

impl Command {
    /// The one table of exceptions.
    pub fn accepts(&self) -> Accepts {
        let all = Accepts { source: true, plain: None, backup: None };
        match self {
            Command::Info
            | Command::Chats(_)
            | Command::Contacts(_)
            | Command::Messages(_)
            | Command::Search(_)
            | Command::Sql(_) => all,
            Command::Attachments(_) => Accepts {
                plain: Some("attachments need a profile: the files are found next to it (not with --plain)"),
                ..all
            },
            Command::Decrypt(_) => {
                Accepts { backup: Some("decrypt works with a Viber profile, not with a backup copy (--backup)"), ..all }
            }
            Command::Events(_) => {
                Accepts { backup: Some("events works with a Viber profile, not with a backup copy (--backup)"), ..all }
            }
            Command::Watch(_) => Accepts {
                source: true,
                plain: Some("watch follows a Viber profile; a plain copy does not change (events --after reads it)"),
                backup: Some("watch works with a Viber profile, not with a backup copy (--backup)"),
            },
            Command::Backup(_) => {
                let no = Some("backup copies a Viber profile; it does not take --backup or --plain");
                Accepts { source: true, plain: no, backup: no }
            }
            Command::Docs(_) | Command::Install(_) | Command::Upgrade(_) | Command::Uninstall(_) => {
                Accepts { source: false, plain: None, backup: None }
            }
        }
    }

    /// Refuses a source the command does not take (`plain`, `backup`: whether --plain and --backup are
    /// given): --backup first, then --backup with --plain, then --plain.
    pub fn check(&self, plain: bool, backup: bool) -> Result<()> {
        let a = self.accepts();
        if !a.source {
            return Ok(());
        }
        if let (Some(why), true) = (a.backup, backup) {
            return fail(why);
        }
        if plain && backup {
            return fail("--backup and --plain cannot be used together");
        }
        if let (Some(why), true) = (a.plain, plain) {
            return fail(why);
        }
        Ok(())
    }

    pub fn run(&self, ctx: &Ctx, sink: &mut dyn Sink) -> Result<Status> {
        match self {
            Command::Info => info::run(ctx, sink),
            Command::Decrypt(p) => decrypt::run(ctx, p, sink),
            Command::Chats(p) => chats::run(ctx, p, sink),
            Command::Contacts(p) => contacts::run(ctx, p, sink),
            Command::Messages(p) => messages::run(ctx, p, sink),
            Command::Search(p) => search::run(ctx, p, sink),
            Command::Attachments(p) => attachments::run(ctx, p, sink),
            Command::Sql(p) => sql::run(ctx, p, sink),
            Command::Watch(p) => watch::run(ctx, p, sink),
            Command::Events(p) => events::run(ctx, p, sink),
            Command::Backup(p) => backup::run(ctx, p, sink),
            Command::Docs(p) => docs::run(p, sink),
            Command::Install(p) => install::run(p, sink),
            Command::Upgrade(p) => install::upgrade(p, sink),
            Command::Uninstall(p) => install::uninstall(p, sink),
        }
    }
}

/// `--since`, `--until`: a local time or nothing.
fn time_arg(s: Option<&str>) -> Result<Option<i64>> {
    s.filter(|s| !s.is_empty()).map(parse_time).transpose()
}

/// `--chat` of watch/events: chat ids, or None for all chats.
fn chat_ids(data: &Data, chats: &[String]) -> Result<Option<Vec<i64>>> {
    if chats.is_empty() {
        return Ok(None);
    }
    chats.iter().map(|c| data.resolve_chat(c).map(|c| c.id)).collect::<Result<Vec<_>>>().map(Some)
}

/// `--grep`: a part of the name (any case) or of a phone; a phone typed with spaces, dashes, brackets or
/// a plus is compared by its digits, so "+375 29 123-45-67" finds 375291234567.
fn grep_hit<'a>(grep: &str, name: &str, phones: impl IntoIterator<Item = &'a str>) -> bool {
    if name.to_lowercase().contains(&grep.to_lowercase()) {
        return true;
    }
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let phone_like =
        grep.chars().any(|c| c.is_ascii_digit()) && grep.chars().all(|c| c.is_ascii_digit() || " +-().".contains(c));
    let want = digits(grep);
    phones.into_iter().any(|p| p.contains(grep) || (phone_like && digits(p).contains(&want)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grep_finds_phones_by_digits() {
        let hit = |g: &str| grep_hit(g, "Alice", ["375291234567"]);
        assert!(hit("+375 29 123-45-67") && hit("(29) 123 45 67") && hit("1234567") && hit("ali"));
        assert!(!hit("+375 29 765") && !hit("bob"));
    }
}
