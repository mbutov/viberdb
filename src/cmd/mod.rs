//! The commands. Each is a file with `Params` (clap) and `run(ctx, &params, sink)`: it never prints or
//! exits, its records and notes go to the Sink. The CLI calls `Command::run`; which sources a command takes
//! is `Command::accepts`, nowhere else.

mod attachments;
mod backup;
mod backup_follow;
mod calls;
mod chats;
pub mod contacts;
mod contacts_file;
mod ctx;
mod decrypt;
mod diff;
mod docs;
mod events;
pub mod export;
mod follow;
mod forget;
mod info;
mod install;
mod links;
mod members;
mod messages;
mod render;
mod restore;
mod search;
mod sql;
mod stats;
mod watch;
pub mod web_files;

use clap::Subcommand;

use crate::base::error::{Result, fail};
use crate::history::{Data, parse_time};
use crate::out::Sink;
use crate::viber::codes::{TYPE_NAMES, TypeSet};

pub use backup_follow::follow_dir;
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
    /// the members of a chat: role, messages, the last one; --history the joins and leaves
    Members(members::Params),
    /// find messages whose text, file name, link, shared contact or pin contains TEXT, newest first
    Search(search::Params),
    /// the call log: calls with the other party, direction, outcome and duration, newest first; totals
    Calls(calls::Params),
    /// how many messages, by chat, author, type, period, hour or day of week; without --by a summary
    Stats(stats::Params),
    /// files of a chat: where they are, copy them out
    Attachments(attachments::Params),
    /// the links of a chat or of every chat: the address, the site, the title of the preview; totals
    Links(links::Params),
    /// run SQL on the decrypted copy (read-only)
    Sql(sql::Params),
    /// follow a running Viber: print new messages, edits, reactions and deletions until stopped
    Watch(watch::Params),
    /// print what Viber recorded after a cursor, then the new cursor (for agents that look from time to time)
    Events(events::Params),
    /// make or update the backup copy of the history in DIR (for cron), or check it
    Backup(backup::Params),
    /// write chats into DIR as pages a browser opens without viberdb, with their files and JSON Lines
    Export(export::Params),
    /// what changed from one source to another: new messages, edits, deletions with the content kept
    Diff(diff::Params),
    /// remove chosen messages from a backup copy and the deletion journal of the cache, leaving no byte of them
    Forget(forget::Params),
    /// make a database for Viber of the profile and what only a backup copy (--backup DIR) has; Viber is not changed
    Restore(restore::Params),
    /// print the documentation for agents (llms.txt) from the binary
    Docs(docs::Params),
    /// copy this binary into ~/.local/bin (or DIR) to run it as `viberdb`, with its files
    Install(install::Params),
    /// replace this binary with the newest release (sha256-checked)
    Upgrade(install::UpgradeParams),
    /// remove the installed command, its files and the cache with the decrypted copies
    Uninstall(install::UninstallParams),
}

/// Which sources a command takes (002 FR-003/FR-004, 013 FR-024) and whether it is a tool of the MCP
/// server (011 FR-002): None - taken, Some - why not.
pub struct Accepts {
    /// whether the command reads a history at all (the global options of the source apply)
    pub source: bool,
    pub plain: Option<&'static str>,
    pub backup: Option<&'static str>,
    pub mcp: Option<&'static str>,
}

/// The one table of exceptions, by the name of a command (as `viberdb --help` lists it).
pub fn accepts(name: &str) -> Accepts {
    let all = Accepts { source: true, plain: None, backup: None, mcp: None };
    let writes = Some("it writes or changes files; it is not a tool");
    match name {
        "info" | "chats" | "contacts" | "messages" | "members" | "search" | "calls" | "stats" | "attachments"
        | "links" | "sql" => all,
        "decrypt" => Accepts {
            backup: Some("decrypt works with a Viber profile, not with a backup copy (--backup)"),
            mcp: writes,
            ..all
        },
        "events" => {
            Accepts { backup: Some("events works with a Viber profile, not with a backup copy (--backup)"), ..all }
        }
        "watch" => Accepts {
            source: true,
            plain: Some("watch follows a Viber profile; a plain copy does not change (events --after reads it)"),
            backup: Some("watch works with a Viber profile, not with a backup copy (--backup)"),
            mcp: Some("watch runs until stopped; the tool events waits for new events (wait)"),
        },
        "backup" => {
            let no = Some("backup copies a Viber profile; it does not take --backup or --plain");
            Accepts { source: true, plain: no, backup: no, mcp: writes }
        }
        "export" => Accepts { mcp: writes, ..all },
        "diff" => {
            let args = Some("diff takes its sources as arguments: OLD [NEW], not --backup or --plain");
            Accepts { source: true, plain: args, backup: args, mcp: Some("diff compares sources given as arguments") }
        }
        "restore" => Accepts {
            plain: Some("restore fills the database of a Viber profile; it does not take --plain"),
            mcp: writes,
            ..all
        },
        "docs" => Accepts { source: false, plain: None, backup: None, mcp: None },
        _ => Accepts { source: false, plain: None, backup: None, mcp: writes },
    }
}

impl Command {
    /// The name of the command, as `viberdb --help` lists it.
    pub fn name(&self) -> &'static str {
        match self {
            Command::Info => "info",
            Command::Decrypt(_) => "decrypt",
            Command::Chats(_) => "chats",
            Command::Contacts(_) => "contacts",
            Command::Messages(_) => "messages",
            Command::Members(_) => "members",
            Command::Search(_) => "search",
            Command::Calls(_) => "calls",
            Command::Stats(_) => "stats",
            Command::Attachments(_) => "attachments",
            Command::Links(_) => "links",
            Command::Sql(_) => "sql",
            Command::Watch(_) => "watch",
            Command::Events(_) => "events",
            Command::Backup(_) => "backup",
            Command::Export(_) => "export",
            Command::Diff(_) => "diff",
            Command::Forget(_) => "forget",
            Command::Restore(_) => "restore",
            Command::Docs(_) => "docs",
            Command::Install(_) => "install",
            Command::Upgrade(_) => "upgrade",
            Command::Uninstall(_) => "uninstall",
        }
    }

    /// The file that takes stdout and stderr instead (`backup --follow --log FILE`).
    pub fn log_file(&self) -> Option<&str> {
        match self {
            Command::Backup(p) => p.log.as_deref(),
            _ => None,
        }
    }

    pub fn accepts(&self) -> Accepts {
        accepts(self.name())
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
            Command::Members(p) => members::run(ctx, p, sink),
            Command::Search(p) => search::run(ctx, p, sink),
            Command::Calls(p) => calls::run(ctx, p, sink),
            Command::Stats(p) => stats::run(ctx, p, sink),
            Command::Attachments(p) => attachments::run(ctx, p, sink),
            Command::Links(p) => links::run(ctx, p, sink),
            Command::Sql(p) => sql::run(ctx, p, sink),
            Command::Watch(p) => watch::run(ctx, p, sink),
            Command::Events(p) => events::run(ctx, p, sink),
            Command::Backup(p) => backup::run(ctx, p, sink),
            Command::Export(p) => export::run(ctx, p, sink),
            Command::Diff(p) => diff::run(ctx, p, sink),
            Command::Forget(p) => forget::run(ctx, p, sink),
            Command::Restore(p) => restore::run(ctx, p, sink),
            Command::Docs(p) => docs::run(p, sink),
            Command::Install(p) => install::run(p, sink),
            Command::Upgrade(p) => install::upgrade(p, sink),
            Command::Uninstall(p) => install::uninstall(p, sink),
        }
    }
}

/// `--chat` and `--kind` of `search` and `stats`: the chats to look in, None for all.
fn chats_of_kind(data: &Data, chat: Option<&str>, kind: Option<chats::Kind>) -> Result<Option<Vec<i64>>> {
    let one = chat.filter(|c| !c.is_empty()).map(|c| data.resolve_chat(c)).transpose()?;
    let Some(kind) = kind.map(chats::Kind::as_str) else { return Ok(one.map(|c| vec![c.id])) };
    Ok(Some(match one {
        Some(c) => (c.kind == kind).then_some(c.id).into_iter().collect(),
        None => data.chats()?.iter().filter(|c| c.kind == kind).map(|c| c.id).collect(),
    }))
}

/// `--since`, `--until`: a local time or nothing.
fn time_arg(s: Option<&str>) -> Result<Option<i64>> {
    s.filter(|s| !s.is_empty()).map(parse_time).transpose()
}

/// `--type`: the codes of the names, None without one; an unknown name or `reaction` fails with the list.
fn type_set(names: &[String]) -> Result<Option<TypeSet>> {
    let names: Vec<&str> = names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()).collect();
    if names.is_empty() {
        return Ok(None);
    }
    let mut set = TypeSet::default();
    for n in names {
        if !set.add(n) {
            return fail(format!("unknown type '{n}'; types: {}", TYPE_NAMES.join(", ")));
        }
    }
    Ok(Some(set))
}

/// `--chat` of watch/events: chat ids, or None for all chats.
fn chat_ids(data: &Data, chats: &[String]) -> Result<Option<Vec<i64>>> {
    if chats.is_empty() {
        return Ok(None);
    }
    chats.iter().map(|c| data.resolve_chat(c).map(|c| c.id)).collect::<Result<Vec<_>>>().map(Some)
}
