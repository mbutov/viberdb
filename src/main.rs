//! viberdb command line. Run `viberdb --help` or `viberdb <command> --help`.

mod base;
mod history;
mod out;
/// Synthetic SEE databases and WAL journals for the tests, shared with the tests in tests/.
#[cfg(test)]
#[path = "../tests/support/sample.rs"]
mod sample;
mod setup;
mod store;
mod watch;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::{Map, Value};

use crate::base::{paths, platform, sqlite};
use crate::setup::bundle;
use crate::store::{backup, cache, decrypt, journal, live};

use crate::base::error::{Error, IoContext, Result, fail};
use crate::base::hash::md5_file;
use crate::base::json::{plain, truthy};
use crate::base::paths::{abspath, extension, show};
use crate::history::{Attachments, Chat, Cursor, Data, Found, Message, Query, field, has_file, parse_time};
use crate::out::{Format, Out, json_line, json_pretty};
use crate::store::decrypt::{Decrypted, Session, decrypt};
use crate::store::profile::{Account, Profile};

#[derive(Parser)]
#[command(
    name = "viberdb",
    about = "Read-only access to the local history of Viber Desktop on Linux, macOS and Windows."
)]
#[command(disable_version_flag = true, subcommand_required = false)]
struct Cli {
    /// show program's version number and exit
    #[arg(long)]
    version: bool,
    #[command(flatten)]
    src: Source,
    /// output format (json = JSON Lines)
    #[arg(long, value_enum, default_value = "text", global = true)]
    format: Format,
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

/// Where the data is.
#[derive(Args)]
#[command(next_help_heading = "where the data is")]
struct Source {
    /// Viber profile directory or its copy (default: ~/.ViberPC, on macOS ~/Library/Application Support/ViberPC)
    #[arg(long, value_name = "DIR", global = true)]
    profile: Option<String>,
    /// account (phone number directory) if the profile has several; with --plain: the owner's phone
    #[arg(long, value_name = "PHONE", global = true)]
    account: Option<String>,
    /// machine id of the machine the profile comes from (default: <profile>/machine-id, then this machine's:
    /// /etc/machine-id, on macOS IOPlatformUUID)
    #[arg(long, value_name = "ID|FILE", global = true)]
    machine_id: Option<String>,
    /// OS user of the profile owner (older key scheme)
    #[arg(long, value_name = "NAME", global = true)]
    user: Option<String>,
    /// raw hexkey (hex digits), tried before the key schemes
    #[arg(long, value_name = "HEX", global = true)]
    key: Option<String>,
    /// folder with files received in Viber (default: <profile>/ViberDownloads, ~/Documents/ViberDownloads)
    #[arg(long, value_name = "DIR", global = true)]
    downloads: Option<String>,
    /// use an already decrypted copy, no profile needed
    #[arg(long, value_name = "FILE", global = true)]
    plain: Option<String>,
    /// read a backup copy made by `viberdb backup DIR`, no profile needed
    #[arg(long, value_name = "DIR", global = true)]
    backup: Option<String>,
    /// build the cache of the account anew instead of syncing it page by page
    #[arg(long, global = true)]
    refresh: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Kind {
    Group,
    Direct,
}

#[derive(Subcommand)]
enum Cmd {
    /// profile, accounts, key scheme, counts
    Info,
    /// sync the decrypted copy in the cache and print its path, or write it into a file
    Decrypt {
        /// output file (default: only the cache in ~/.cache/viberdb); never inside the Viber profile
        #[arg(short, long, value_name = "FILE")]
        output: Option<String>,
        /// replace an existing output file that is not an SQLite database
        #[arg(long)]
        force: bool,
    },
    /// list chats, newest first
    Chats {
        /// name or phone contains TEXT
        #[arg(long, value_name = "TEXT")]
        grep: Option<String>,
        #[arg(long, value_enum)]
        kind: Option<Kind>,
        /// also chats without messages
        #[arg(long)]
        all: bool,
        #[arg(long)]
        limit: Option<usize>,
    },
    /// list contacts
    Contacts {
        #[arg(long, value_name = "TEXT")]
        grep: Option<String>,
    },
    /// messages of one chat
    Messages {
        /// chat id, name, part of the name or phone of a direct chat
        chat: String,
        /// YYYY-MM-DD[ HH:MM], local time
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        #[arg(long, value_name = "TIME")]
        until: Option<String>,
        /// only the last N messages
        #[arg(long, value_name = "N")]
        last: Option<i64>,
        /// include reactions (likes)
        #[arg(long)]
        reactions: bool,
        /// resolve local paths of attachments
        #[arg(long)]
        files: bool,
    },
    /// find messages whose text, file name, link, shared contact or pin contains TEXT, newest first
    Search {
        text: String,
        #[arg(long)]
        chat: Option<String>,
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        #[arg(long, value_name = "TIME")]
        until: Option<String>,
        #[arg(long, default_value_t = 200)]
        limit: i64,
        /// also match anywhere in the JSON metadata of messages (keys and technical values too)
        #[arg(long)]
        meta: bool,
    },
    /// files of a chat: where they are, copy them out
    Attachments {
        chat: String,
        #[arg(long, value_name = "TIME")]
        since: Option<String>,
        #[arg(long, value_name = "TIME")]
        until: Option<String>,
        /// copy found files as DIR/YYYY-MM/<time>_<sender>.<ext>
        #[arg(long, value_name = "DIR")]
        copy_to: Option<String>,
        /// list only attachments not found on disk
        #[arg(long)]
        missing: bool,
    },
    /// run SQL on the decrypted copy (read-only)
    Sql { query: String },
    /// follow a running Viber: print new messages, edits, reactions and deletions until stopped
    Watch {
        /// only this chat (id, name, part of the name or phone of a direct chat); repeat for several
        #[arg(long, value_name = "CHAT")]
        chat: Vec<String>,
        /// include reactions (likes)
        #[arg(long)]
        reactions: bool,
        /// first print what came after a cursor, or since an age (30s, 10m, 2h, 1d) or a local time
        #[arg(long, value_name = "CURSOR|AGE|TIME")]
        since: Option<String>,
        /// seconds between two looks at viber.db, 0.2-60 (a look is a stat of two files)
        #[arg(long, value_name = "SECONDS", default_value_t = 2.0)]
        interval: f64,
    },
    /// print what Viber recorded after a cursor, then the new cursor (for agents that look from time to time)
    Events {
        /// a cursor of an earlier `events` or `watch`; without it only the current cursor is printed
        #[arg(long, value_name = "CURSOR")]
        after: Option<String>,
        /// only this chat; repeat for several
        #[arg(long, value_name = "CHAT")]
        chat: Vec<String>,
        /// include reactions (likes)
        #[arg(long)]
        reactions: bool,
        /// at most N events; the cursor then points after the last one printed
        #[arg(long, value_name = "N")]
        limit: Option<usize>,
        /// when nothing came after the cursor, wait up to SECONDS (0-120) for the first event
        #[arg(long, value_name = "SECONDS", default_value_t = 0, value_parser = clap::value_parser!(u64).range(0..=120))]
        wait: u64,
        /// seconds between two looks at viber.db while waiting, 0.2-60
        #[arg(long, value_name = "SECONDS", default_value_t = 2.0)]
        interval: f64,
    },
    /// make or update the backup copy of the history in DIR (for cron), or check it
    Backup {
        /// the backup directory; it must exist
        dir: String,
        /// only the history, no files of messages, thumbnails or avatars
        #[arg(long)]
        no_files: bool,
        /// take a non-empty directory that is not a backup yet (its other files are left alone)
        #[arg(long)]
        force: bool,
        /// check the copy against its manifest instead of updating it
        #[arg(long)]
        check: bool,
        /// with --check: remove extra files and copy missing or damaged ones again from the machine
        #[arg(long, requires = "check")]
        repair: bool,
    },
    /// print the documentation for agents (llms.txt) from the binary
    Docs {
        /// the whole documentation (llms-full.txt)
        #[arg(long)]
        full: bool,
    },
    /// copy this binary into ~/.local/bin (or DIR) to run it as `viberdb`, with its files
    Install {
        /// directory for the command (default $XDG_BIN_HOME or ~/.local/bin)
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
    },
    /// replace this binary with the newest release (sha256-checked)
    Upgrade {
        /// this release instead of the newest, e.g. 0.4.0
        #[arg(long, value_name = "TAG")]
        version: Option<String>,
        /// download even if it is the same version
        #[arg(long)]
        force: bool,
    },
    /// remove the installed command, its files and the cache with the decrypted copies
    Uninstall {
        /// directory of the command (default $XDG_BIN_HOME or ~/.local/bin)
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
        /// keep ~/.cache/viberdb
        #[arg(long)]
        keep_cache: bool,
    },
}

/// The opened data with what it came from; profile, account and decrypted are None for --plain and
/// --backup.
struct Opened {
    data: Data,
    profile: Option<Profile>,
    account: Option<Account>,
    path: PathBuf,
    decrypted: Option<Decrypted>,
    /// --backup: the directory and the account of the copy
    backup: Option<(PathBuf, backup::manifest::AccountEntry)>,
}

impl Source {
    fn profile(&self) -> Result<Profile> {
        Profile::new(
            self.profile.as_deref(),
            self.machine_id.as_deref(),
            self.user.as_deref(),
            self.downloads.as_deref(),
        )
    }

    /// --key as given, checked: hex digits only, an even number of them.
    fn key(&self) -> Result<Option<&str>> {
        match self.key.as_deref().filter(|k| !k.is_empty()) {
            None => Ok(None),
            Some(k) if k.len().is_multiple_of(2) && k.chars().all(|c| c.is_ascii_hexdigit()) => Ok(Some(k)),
            Some(_) => fail("--key must be a hex string with an even number of digits"),
        }
    }

    /// The history: the --plain copy, or the cache of the account synced first (the connection to the cache
    /// is opened only after the sync).
    fn open(&self) -> Result<Opened> {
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
        let data = Data::open(d.path(), Some(&acc.id))?;
        let path = d.path().to_path_buf();
        Ok(Opened { data, profile: Some(prof), account: Some(acc), path, decrypted: Some(d), backup: None })
    }

    /// --backup DIR, absolute; refused together with --plain.
    fn backup_dir(&self) -> Result<Option<PathBuf>> {
        match (&self.backup, &self.plain) {
            (Some(_), Some(_)) => fail("--backup and --plain cannot be used together"),
            (Some(b), None) => Ok(Some(abspath(paths::expand_user(b)))),
            _ => Ok(None),
        }
    }

    /// Fails for a command that needs the profile (spec 002 FR-004).
    fn refuse_backup(&self, what: &str) -> Result<()> {
        if self.backup.is_some() {
            return fail(format!("{what} works with a Viber profile, not with a backup copy (--backup)"));
        }
        Ok(())
    }
}

#[expect(clippy::ref_option, reason = "R4: the command becomes a Params struct in a file of its own")]
fn time_arg(s: &Option<String>) -> Result<Option<i64>> {
    s.as_deref().filter(|s| !s.is_empty()).map(parse_time).transpose()
}

/// The first n characters (not bytes).
fn chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn fmt_message(m: &Message, with_chat: bool, path: Option<&str>) -> String {
    let mut head = format!("{} ", field(m, "time"));
    if with_chat {
        head += &format!("[{}] ", field(m, "chat"));
    }
    head += field(m, "sender");
    let mut body = plain(&m["text"]);
    let kind = field(m, "type");
    if kind != "text" {
        let mut label = kind.to_string();
        if truthy(&m["file_name"]) {
            label += &format!(": {}", plain(&m["file_name"]));
        }
        body = format!("[{label}] {body}").trim_end().to_string();
    }
    if let Some(p) = path.filter(|p| !p.is_empty()) {
        body += &format!("  <{p}>");
    }
    if truthy(&m["reply_text"]) {
        body = format!("(reply to: {}) {body}", chars(&plain(&m["reply_text"]), 60));
    }
    format!("{head}: {}", body.replace('\n', "\n    "))
}

/// An event record of watch/events as text.
fn fmt_event(r: &Message) -> String {
    match field(r, "event") {
        "deleted" => format!(
            "{} [{}] a message was deleted (for {})",
            field(r, "time"),
            field(r, "chat"),
            field(r, "deleted_for")
        ),
        "edited" => format!("{} (edited)", fmt_message(r, true, None)),
        _ => fmt_message(r, true, None),
    }
}

/// --chat of watch/events: chat ids, or None for all chats.
fn chat_ids(data: &Data, chats: &[String]) -> Result<Option<Vec<i64>>> {
    if chats.is_empty() {
        return Ok(None);
    }
    chats.iter().map(|c| data.resolve_chat(c).map(|c| c.id)).collect::<Result<Vec<_>>>().map(Some)
}

// --- commands -----------------------------------------------------------------------------
#[expect(clippy::too_many_lines, reason = "R4: the command becomes a Params struct in a file of its own")]
fn cmd_info(a: &Cli, out: &mut Out) -> Result<u8> {
    let s = &a.src;
    let mut info = Map::new();
    if let Some(dir) = s.backup_dir()? {
        info = backup::info(&dir)?;
    } else if let Some(plain) = &s.plain {
        info.insert("plain".into(), Value::from(show(&abspath(plain))));
    } else {
        let prof = s.profile()?;
        let source = if prof.machine_id_given() {
            "given"
        } else if prof.is_copy() {
            "profile/machine-id"
        } else {
            platform::MACHINE_ID_SOURCE
        };
        let accounts: Vec<Value> = prof.accounts()?.iter().map(|acc| Value::Object(acc.to_json())).collect();
        info.insert("profile".into(), Value::from(show(&prof.path)));
        info.insert("copy".into(), Value::Bool(prof.is_copy()));
        info.insert("owner".into(), Value::from(prof.owner()));
        info.insert("machine_id_source".into(), Value::from(source));
        info.insert("downloads".into(), prof.downloads_dirs().iter().map(|d| Value::from(show(d))).collect());
        info.insert("accounts".into(), Value::Array(accounts));
    }
    match info_counts(s) {
        Ok(more) => info.extend(more),
        Err(Error::Io(e)) => return Err(Error::Io(e)),
        Err(e) => {
            info.insert("error".into(), Value::from(e.to_string()));
        }
    }
    match a.format {
        Format::Text => {
            for (k, v) in &info {
                if k == "accounts" {
                    for acc in v.as_array().into_iter().flatten() {
                        let tail = match acc.get("has_db") {
                            Some(v) => format!("viber.db={}", plain(v)),
                            None => format!(
                                "in_profile={} schema={} messages={} state={}",
                                plain(&acc["in_profile"]),
                                plain(&acc["schema_version"]),
                                plain(&acc["messages"]),
                                plain(&acc["state"])
                            ),
                        };
                        out.line(&format!(
                            "account     : {} {} default={} {tail}",
                            plain(&acc["id"]),
                            plain(&acc["nick"]),
                            plain(&acc["default"]),
                        ))?;
                    }
                } else {
                    out.line(&format!("{k:12}: {}", plain(v)))?;
                }
            }
        }
        Format::Json => out.line(&json_pretty(&Value::Object(info.clone())))?,
        Format::Tsv => out.line(&json_line(&Value::Object(info.clone())))?,
    }
    Ok(u8::from(info.contains_key("error")))
}

/// Schemas of the account database described in docs/en/schema.md.
const DESCRIBED_SCHEMAS: [i64; 3] = [69, 83, 85];

fn info_counts(s: &Source) -> Result<Map<String, Value>> {
    let o = s.open()?;
    let c = &o.data.con;
    let one = |sql: &str| -> Result<Value> { Ok(c.query_row(sql, [], |r| r.get_ref(0).map(sqlite::json))?) };
    let mut m = Map::new();
    if let Some(acc) = &o.account {
        m.insert("account".into(), Value::from(acc.id.clone()));
    }
    if let Some((_, entry)) = &o.backup {
        m.insert("account".into(), Value::from(entry.id.clone()));
    }
    m.insert("decrypted".into(), Value::from(show(&o.path)));
    if let Some(d) = &o.decrypted {
        let r = &d.report;
        m.insert("key_scheme".into(), Value::from(d.key_scheme));
        m.insert("cache".into(), Value::from(show(d.path())));
        m.insert("cached".into(), Value::Bool(r.sync != cache::Sync::Fresh));
        m.insert("synced".into(), Value::from(r.synced.clone()));
        m.insert("sync".into(), Value::from(r.sync.as_str()));
        let report = serde_json::json!({
            "rebuilt": r.rebuilt, "pages": r.pages, "rewritten": r.rewritten, "added": r.added, "cut": r.cut,
            "wal_frames": r.wal_frames, "attempts": r.attempts, "deleted": r.deleted,
        });
        m.insert("sync_report".into(), report);
    }
    // spec 014 FR-008: the schema (the last row of Versions, e.g. 69.0.0.0 -> 69) and the Viber that wrote last
    let schema = c
        .query_row("select VersionNumber from Versions order by rowid desc limit 1", [], |r| {
            r.get_ref(0).map(sqlite::text)
        })
        .ok()
        .and_then(|v| v.split('.').next().and_then(|n| n.trim().parse::<i64>().ok()));
    m.insert("schema_version".into(), schema.map_or(Value::Null, Value::from));
    m.insert("schema_described".into(), Value::Bool(schema.is_some_and(|v| DESCRIBED_SCHEMAS.contains(&v))));
    let viber_version =
        c.query_row("select Value from Settings where Title = 'ViberVersion'", [], |r| r.get_ref(0).map(sqlite::text));
    m.insert("viber_version".into(), viber_version.ok().map_or(Value::Null, Value::from));
    m.insert("events".into(), one("select count(*) from Events")?);
    m.insert("chats".into(), one("select count(*) from ChatInfo")?);
    m.insert("contacts".into(), one("select count(*) from Contact")?);
    m.insert("last_event".into(), one("select datetime(max(TimeStamp)/1000,'unixepoch','localtime') from Events")?);
    Ok(m)
}

#[expect(clippy::ref_option, reason = "R4: the command becomes a Params struct in a file of its own")]
fn cmd_decrypt(a: &Cli, out: &mut Out, output: &Option<String>, force: bool) -> Result<u8> {
    let s = &a.src;
    s.refuse_backup("decrypt")?;
    let key = s.key()?;
    let prof = s.profile()?;
    let acc = prof.account(s.account.as_deref())?;
    let target = output.as_deref().map(abspath);
    if let Some(t) = &target {
        decrypt::check_output(&prof, t, force)?;
    }
    let d = decrypt(&prof, &acc, key, s.refresh)?;
    let path = match &target {
        Some(t) => {
            cache::copy_to(&d.cache, t)?;
            t.clone()
        }
        None => d.path().to_path_buf(),
    };
    out.line(&show(&path))?;
    out.flush()?;
    crate::note!("key scheme: {}", d.key_scheme);
    Ok(0)
}

fn chat_row(c: &Chat) -> Map<String, Value> {
    let mut d = Map::new();
    d.insert("id".into(), Value::from(c.id));
    d.insert("kind".into(), Value::from(c.kind));
    d.insert("name".into(), Value::from(c.name.clone()));
    d.insert("members".into(), Value::from(c.members));
    d.insert("messages".into(), Value::from(c.messages));
    d.insert("first".into(), Value::from(c.first.clone()));
    d.insert("last".into(), Value::from(c.last.clone()));
    d.insert("phones".into(), Value::from(if c.kind == "direct" { c.phones.join(" ") } else { String::new() }));
    d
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

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_chats(
    a: &Cli,
    out: &mut Out,
    grep: &Option<String>,
    kind: Option<Kind>,
    all: bool,
    limit: Option<usize>,
) -> Result<u8> {
    let o = a.src.open()?;
    let mut n = 0;
    for c in o.data.chats()? {
        if let Some(g) = grep.as_deref().filter(|g| !g.is_empty())
            && !grep_hit(g, &c.name, c.phones.iter().map(String::as_str))
        {
            continue;
        }
        let want = match kind {
            Some(Kind::Group) => "group",
            Some(Kind::Direct) => "direct",
            None => c.kind,
        };
        if c.kind != want || (!all && c.messages == 0) {
            continue;
        }
        let d = chat_row(c);
        let phones = field(&d, "phones");
        let text = format!(
            "{:>6}  {:6}  {:>6}  {:16}  {}{}",
            c.id,
            c.kind,
            c.messages,
            chars(&c.last, 16),
            c.name,
            if phones.is_empty() { String::new() } else { format!("  {phones}") }
        );
        out.row(&d, &text)?;
        n += 1;
        if limit.is_some_and(|l| l > 0 && n >= l) {
            break;
        }
    }
    Ok(0)
}

#[expect(clippy::ref_option, reason = "R4: the command becomes a Params struct in a file of its own")]
fn cmd_contacts(a: &Cli, out: &mut Out, grep: &Option<String>) -> Result<u8> {
    let o = a.src.open()?;
    let mut contacts = o.data.contacts.clone();
    contacts.sort_by_key(|c| c.name.to_lowercase());
    for c in contacts {
        if let Some(g) = grep.as_deref().filter(|g| !g.is_empty())
            && !grep_hit(g, &c.name, [c.phone.as_str()])
        {
            continue;
        }
        if c.name.is_empty() && c.phone.is_empty() {
            continue;
        }
        out.row(&c.to_json(), &format!("{:>6}  {:16}  {}", c.id, c.phone, c.name))?;
    }
    Ok(0)
}

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_messages(
    a: &Cli,
    out: &mut Out,
    chat: &str,
    since: &Option<String>,
    until: &Option<String>,
    last: Option<i64>,
    reactions: bool,
    files: bool,
) -> Result<u8> {
    let o = a.src.open()?;
    let chat = o.data.resolve_chat(chat)?;
    let att = match (&o.profile, &o.account, &o.backup) {
        _ if !files => None,
        (Some(p), Some(acc), _) => Some(Attachments::new(p, acc)),
        (_, _, Some((dir, entry))) => Some(Attachments::in_backup(dir, &entry.files)),
        _ => None,
    };
    if files && att.is_none() {
        crate::note!("viberdb: --files needs a profile (not --plain): no local paths");
    }
    let last = last.filter(|&n| n != 0);
    let q = Query {
        chat_ids: Some(&[chat.id]),
        since: time_arg(since)?,
        until: time_arg(until)?,
        limit: last,
        reactions,
        newest_first: last.is_some(),
        ..Default::default()
    };
    let mut rows = Vec::new();
    o.data.messages(&q, |m| {
        rows.push(m);
        Ok(())
    })?;
    if last.is_some() {
        rows.reverse();
    }
    if a.format == Format::Text {
        crate::note!("# {} (chat {}, {})", chat.name, chat.id, chat.kind);
    }
    for mut m in rows {
        let path = match &att {
            Some(att) if has_file(&m) => Some(att.resolve(&m).0),
            _ => None,
        };
        if let Some(p) = &path {
            m.insert("local_path".into(), Value::from(p.clone()));
        }
        let text = fmt_message(&m, false, path.as_deref());
        out.row(&m, &text)?;
    }
    Ok(0)
}

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_events(
    a: &Cli,
    out: &mut Out,
    after: &Option<String>,
    chats: &[String],
    reactions: bool,
    limit: Option<usize>,
    wait: watch::Wait,
) -> Result<u8> {
    a.src.refuse_backup("events")?;
    let pause = watch::interval(wait.interval)?;
    let from = after.as_deref().filter(|s| !s.is_empty()).map(watch::parse_cursor).transpose()?;
    let limit = limit.filter(|&n| n > 0);
    if a.src.plain.is_some() {
        // a plain copy does not change: no waiting, no deletions (002 FR-004)
        let o = a.src.open()?;
        let ids = chat_ids(&o.data, chats)?;
        let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
        let batch = match from {
            None => watch::Batch {
                cursor: watch::end(&o.data, watch::Deletions::Plain, Cursor::default())?,
                ..Default::default()
            },
            Some(c) => watch::after(&o.data, watch::Deletions::Plain, c, &f, limit)?,
        };
        return print_events(a, out, &batch);
    }
    let prof = a.src.profile()?;
    let acc = prof.account(a.src.account.as_deref())?;
    let session = Session::new(&paths::cache(), &prof, &acc, a.src.key()?)?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(wait.secs);
    let mut refresh = a.src.refresh;
    loop {
        let seen = live::State::of(&acc.db);
        let report = session.sync(refresh)?;
        refresh = false;
        // read, then close the cache and the journal before the next sync
        let batch = {
            let data = Data::open(&session.cache.db, Some(&acc.id))?;
            let journal = journal::Journal::open(&session.cache.deleted)?;
            let deletions = watch::Deletions::Journal(journal.as_ref());
            let ids = chat_ids(&data, chats)?;
            let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
            match from {
                None => watch::Batch { cursor: watch::end(&data, deletions, Cursor::default())?, ..Default::default() },
                Some(c) => watch::after(&data, deletions, c, &f, limit)?,
            }
        };
        if from.is_none()
            || !batch.records.is_empty()
            || !watch::changed(&acc.db, &seen, pause, deadline, &session.cache)?
        {
            if report.sync == cache::Sync::Stale {
                crate::note!(
                    "viberdb: {}; the data may lag behind (cache of {})",
                    decrypt::lag_reason(&report),
                    report.synced
                );
            }
            return print_events(a, out, &batch);
        }
    }
}

/// The records of `events`, its warnings on stderr, and the cursor to pass next time: the last line (in tsv,
/// where rows have the columns of the header, on stderr).
fn print_events(a: &Cli, out: &mut Out, batch: &watch::Batch) -> Result<u8> {
    for w in &batch.warnings {
        crate::note!("viberdb: {w}");
    }
    out.columns(watch::COLUMNS);
    for r in &batch.records {
        out.row(r, &fmt_event(r))?;
    }
    let cursor = batch.cursor;
    if a.format == Format::Tsv {
        out.flush()?;
        crate::note!("cursor {cursor}");
    } else {
        let mut c = Map::new();
        c.insert("event".into(), Value::from("cursor"));
        c.insert("cursor".into(), Value::from(cursor.to_string()));
        if a.format == Format::Json {
            out.line(&json_line(&Value::Object(c)))?;
        } else {
            out.line(&format!("cursor {cursor}"))?;
        }
    }
    Ok(0)
}

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_watch(
    a: &Cli,
    out: &mut Out,
    chats: &[String],
    reactions: bool,
    since: &Option<String>,
    interval: f64,
) -> Result<u8> {
    a.src.refuse_backup("watch")?;
    let pause = watch::interval(interval)?;
    if a.src.plain.is_some() {
        return fail("watch follows a Viber profile; a plain copy does not change (events --after reads it)");
    }
    let since = since
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| watch::parse_since(s, chrono::Utc::now().timestamp_millis()))
        .transpose()?;
    let prof = a.src.profile()?;
    let acc = prof.account(a.src.account.as_deref())?;
    let session = Session::new(&paths::cache(), &prof, &acc, a.src.key()?)?;
    if session.cache.load_meta().is_none() {
        crate::note!("viberdb: building the cache of the account (once)");
    }
    out.columns(watch::COLUMNS);
    let mut seen = live::State::of(&acc.db);
    let report = session.sync(a.src.refresh)?;
    if report.sync == cache::Sync::Stale {
        crate::note!("viberdb: {}; the data may lag behind (cache of {})", decrypt::lag_reason(&report), report.synced);
    }
    // each look syncs the cache first and only then opens it and the journal; neither stays open across
    // a sync (a rebuilt cache is a new file, and a sync must not drop the POSIX locks of a reader)
    let (ids, mut cursor) = {
        let data = Data::open(&session.cache.db, Some(&acc.id))?;
        let journal = journal::Journal::open(&session.cache.deleted)?;
        let deletions = watch::Deletions::Journal(journal.as_ref());
        let ids = chat_ids(&data, chats)?;
        let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
        let mut cursor = watch::end(&data, deletions, Cursor::default())?;
        match since {
            None => {}
            Some(watch::Since::Cursor(c)) => {
                let batch = watch::after(&data, deletions, c, &f, None)?;
                print_batch(out, &batch)?;
                cursor = batch.cursor;
            }
            Some(watch::Since::Time(t)) => {
                let q = Query { chat_ids: f.chat_ids, since: Some(t), reactions, ..Default::default() };
                data.messages(&q, |m| {
                    let r = watch::record(watch::kind(&m), cursor, m);
                    out.row(&r, &fmt_event(&r))?;
                    Ok(())
                })?;
            }
        }
        (ids, cursor)
    };
    out.flush()?;
    crate::note!("viberdb: watching from cursor {cursor}; Ctrl+C stops");
    let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
    let mut lag = watch::Lag::default();
    let mut failing = false;
    loop {
        std::thread::sleep(pause);
        if platform::stdout_closed() {
            return Ok(0);
        }
        watch::check_cache_dir(&session.cache)?;
        let now = live::State::of(&acc.db);
        if now == seen {
            continue;
        }
        let looked = session.sync(false).and_then(|report| {
            let data = Data::open(&session.cache.db, Some(&acc.id))?;
            let journal = journal::Journal::open(&session.cache.deleted)?;
            let batch = watch::after(&data, watch::Deletions::Journal(journal.as_ref()), cursor, &f, None)?;
            Ok((report, batch))
        });
        let (report, batch) = match looked {
            Ok(r) => r,
            Err(e) => {
                if !failing {
                    crate::note!("viberdb: {e} (trying again)");
                }
                failing = true;
                continue;
            }
        };
        failing = false;
        // a stale answer is consistent but old: the files are looked at again after the interval
        if let Some(w) = lag.update(&report) {
            crate::note!("viberdb: {w}");
        }
        if report.sync != cache::Sync::Stale {
            seen = now;
        }
        print_batch(out, &batch)?;
        cursor = batch.cursor;
        out.flush()?;
    }
}

/// The warnings and records of a batch of `watch`.
fn print_batch(out: &mut Out, batch: &watch::Batch) -> Result<()> {
    for w in &batch.warnings {
        crate::note!("viberdb: {w}");
    }
    for r in &batch.records {
        out.row(r, &fmt_event(r))?;
    }
    Ok(())
}

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_search(
    a: &Cli,
    out: &mut Out,
    text: &str,
    chat: &Option<String>,
    since: &Option<String>,
    until: &Option<String>,
    limit: i64,
    meta: bool,
) -> Result<u8> {
    let o = a.src.open()?;
    let ids = match chat {
        Some(c) => Some(vec![o.data.resolve_chat(c)?.id]),
        None => None,
    };
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(since)?,
        until: time_arg(until)?,
        text: Some(text),
        limit: Some(limit),
        newest_first: true,
        meta,
        ..Default::default()
    };
    o.data.messages(&q, |m| Ok(out.row(&m, &fmt_message(&m, ids.is_none(), None))?))?;
    Ok(0)
}

/// Copy contents, permissions and modification time.
fn copy2(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).at(from)?;
    if let Ok(mtime) = fs::metadata(from).and_then(|m| m.modified()) {
        let _ = fs::File::options().write(true).open(to).and_then(|f| f.set_modified(mtime));
    }
    Ok(())
}

#[expect(
    clippy::ref_option,
    clippy::too_many_arguments,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn cmd_attachments(
    a: &Cli,
    out: &mut Out,
    chat: &str,
    since: &Option<String>,
    until: &Option<String>,
    copy_to: &Option<String>,
    missing: bool,
) -> Result<u8> {
    let o = a.src.open()?;
    let att = match (&o.profile, &o.account, &o.backup) {
        (Some(prof), Some(acc), _) => Attachments::new(prof, acc),
        (_, _, Some((dir, entry))) => Attachments::in_backup(dir, &entry.files),
        _ => return fail("attachments need a profile: the files are found next to it (not with --plain)"),
    };
    let chat = o.data.resolve_chat(chat)?;
    attachments(&o.data, &att, out, &chat, time_arg(since)?, time_arg(until)?, copy_to.as_deref(), missing)
}

#[expect(
    clippy::too_many_arguments,
    clippy::too_many_lines,
    reason = "R4: the command becomes a Params struct in a file of its own"
)]
fn attachments(
    data: &Data,
    att: &Attachments,
    out: &mut Out,
    chat: &Chat,
    since: Option<i64>,
    until: Option<i64>,
    copy_to: Option<&str>,
    missing: bool,
) -> Result<u8> {
    let copy_to = copy_to.filter(|d| !d.is_empty()).map(PathBuf::from);
    if let Some(d) = &copy_to {
        fs::create_dir_all(d).at(d)?;
    }
    let (mut files, mut thumbs, mut absent, mut fresh, mut already) = (0, 0, 0, 0, 0);
    let q = Query { chat_ids: Some(&[chat.id]), since, until, ..Default::default() };
    data.messages(&q, |m| {
        if !has_file(&m) {
            return Ok(());
        }
        let (path, kind) = att.resolve(&m);
        match kind {
            Found::File => files += 1,
            Found::Thumbnail => thumbs += 1,
            Found::Missing => absent += 1,
        }
        if missing && kind != Found::Missing {
            return Ok(());
        }
        let time = field(&m, "time");
        let sender = field(&m, "sender");
        let mut copied = String::new();
        if let (Some(dir), false) = (&copy_to, path.is_empty()) {
            let ext = match extension(&path) {
                "" => extension(&plain(&m["file_name"])).to_string(),
                e => e.to_string(),
            };
            let safe: String = sender.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(30).collect();
            let name = format!(
                "{}_{safe}{}",
                time.replace(':', "").replace(' ', "_"),
                if kind == Found::Thumbnail { "_thumb" } else { "" }
            );
            let base = dir.join(chars(time, 7)).join(name);
            let mut target = format!("{}{ext}", show(&base));
            let mut n = 1;
            // a file copied by an earlier run is reused: same size and md5
            let mut same = false;
            while Path::new(&target).exists() {
                if same_file(Path::new(&path), Path::new(&target)) {
                    same = true;
                    break;
                }
                n += 1;
                target = format!("{}_{n}{ext}", show(&base));
            }
            if same {
                already += 1;
            } else {
                if let Some(parent) = Path::new(&target).parent() {
                    fs::create_dir_all(parent).at(parent)?;
                }
                copy2(Path::new(&path), Path::new(&target))?;
                fresh += 1;
            }
            copied = target;
        }
        let mut d = Map::new();
        d.insert("time".into(), Value::from(time));
        d.insert("sender".into(), Value::from(sender));
        d.insert("type".into(), m["type"].clone());
        d.insert("file_name".into(), m["file_name"].clone());
        d.insert("status".into(), Value::from(kind.as_str()));
        d.insert("path".into(), Value::from(path.clone()));
        d.insert("copied_to".into(), Value::from(copied.clone()));
        d.insert("token".into(), m["token"].clone());
        let what = if truthy(&m["file_name"]) { plain(&m["file_name"]) } else { field(&m, "type").to_string() };
        let text = format!(
            "{time}  {:9}  {:20}  {what}  {}",
            kind.as_str(),
            chars(sender, 20),
            if copied.is_empty() { &path } else { &copied }
        );
        Ok(out.row(&d, &text)?)
    })?;
    out.flush()?;
    let copies = if copy_to.is_some() { format!("; copied {fresh}, already there {already}") } else { String::new() };
    crate::note!("files {files}, thumbnails only {thumbs}, missing {absent}{copies}");
    Ok(0)
}

/// Whether two files have the same size and contents (md5).
fn same_file(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    if size(a).is_none() || size(a) != size(b) {
        return false;
    }
    let md5 = md5_file(a);
    md5.is_some() && md5 == md5_file(b)
}

/// Pragmas `sql` may run with a table or index name as their argument.
const READ_PRAGMAS_WITH_ARGUMENT: [&str; 10] = [
    "table_info",
    "table_xinfo",
    "table_list",
    "index_list",
    "index_info",
    "index_xinfo",
    "foreign_key_list",
    "foreign_key_check",
    "integrity_check",
    "quick_check",
];
/// Pragmas `sql` may run without a value (with one they would change a setting).
const READ_PRAGMAS: [&str; 12] = [
    "user_version",
    "application_id",
    "schema_version",
    "page_size",
    "page_count",
    "freelist_count",
    "encoding",
    "compile_options",
    "database_list",
    "collation_list",
    "function_list",
    "pragma_list",
];

/// `sql` only reads (#81): the connection is read-only already, but VACUUM INTO, ATTACH, temporary tables
/// and setting pragmas would still work - VACUUM INTO writes a decrypted copy to any path. Allowed: reads,
/// SELECT, functions except load_extension, recursive CTEs, the reading pragmas listed above.
fn read_only_sql(con: &mut rusqlite::Connection) -> Result<()> {
    use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    use rusqlite::limits::Limit;
    con.execute_batch("pragma query_only = on")?;
    con.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?; // no ATTACH, and so no VACUUM INTO either
    con.authorizer(Some(|ctx: AuthContext<'_>| match ctx.action {
        AuthAction::Read { .. } | AuthAction::Select | AuthAction::Recursive => Authorization::Allow,
        AuthAction::Function { function_name } if !function_name.eq_ignore_ascii_case("load_extension") => {
            Authorization::Allow
        }
        // pragmas that only read; a value is allowed where it is an argument (a table or index name)
        AuthAction::Pragma { pragma_name, pragma_value } => {
            let name = pragma_name.to_ascii_lowercase();
            let with_argument = READ_PRAGMAS_WITH_ARGUMENT.contains(&name.as_str());
            if with_argument || (pragma_value.is_none() && READ_PRAGMAS.contains(&name.as_str())) {
                Authorization::Allow
            } else {
                Authorization::Deny
            }
        }
        _ => Authorization::Deny,
    }))?;
    Ok(())
}

/// A refused statement of `sql` explained; other errors as they are.
fn sql_error(e: rusqlite::Error) -> Error {
    match e {
        rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::AuthorizationForStatementDenied => {
            Error::Msg("sql only reads: this statement would write or change the connection".into())
        }
        other => Error::from(other),
    }
}

fn cmd_sql(a: &Cli, out: &mut Out, query: &str) -> Result<u8> {
    let mut o = a.src.open()?;
    read_only_sql(&mut o.data.con)?;
    let mut st = o.data.con.prepare(query).map_err(sql_error)?;
    let cols: Vec<String> = st.column_names().map(str::to_string).collect();
    if a.format == Format::Text && !cols.is_empty() {
        out.line(&cols.join("|"))?;
    }
    let mut rows = st.query([]).map_err(sql_error)?;
    while let Some(r) = rows.next().map_err(sql_error)? {
        let vals: Vec<Value> =
            (0..cols.len()).map(|i| r.get_ref(i).map(sqlite::json)).collect::<rusqlite::Result<_>>()?;
        let mut d = Map::new();
        for (c, v) in cols.iter().zip(&vals) {
            d.insert(c.clone(), v.clone());
        }
        let text: Vec<String> = vals.iter().map(|v| if v.is_null() { String::new() } else { plain(v) }).collect();
        out.row(&d, &text.join("|"))?;
    }
    Ok(0)
}

#[expect(clippy::too_many_arguments, reason = "R4: the command becomes a Params struct in a file of its own")]
fn cmd_backup(a: &Cli, out: &mut Out, dir: &str, no_files: bool, force: bool, check: bool, repair: bool) -> Result<u8> {
    let s = &a.src;
    if s.backup.is_some() || s.plain.is_some() {
        return fail("backup copies a Viber profile; it does not take --backup or --plain");
    }
    let dir = abspath(paths::expand_user(dir));
    let outcome = if check {
        backup::check(&dir, repair)?
    } else {
        let prof = s.profile()?;
        let opts = backup::Options {
            dir: &dir,
            no_files,
            force,
            account: s.account.as_deref(),
            key: s.key()?,
            refresh: s.refresh,
            cache_dir: paths::cache(),
        };
        backup::run(&prof, &opts)?
    };
    for line in &outcome.notes {
        crate::note!("{line}");
    }
    for r in &outcome.rows {
        out.row(r, &backup::row_text(r))?;
    }
    Ok(u8::from(outcome.failed))
}

fn cmd_install(out: &mut Out, dir: Option<&str>) -> Result<u8> {
    let bin = setup::bin_dir(dir);
    let got = setup::install(&setup::current_exe()?, &bin)?;
    let data = bundle::data_dir();
    bundle::write_data(&data)?;
    if got.already {
        out.line(&format!("viberdb {} is installed as {}", setup::VERSION, show(&got.path)))?;
    } else {
        out.line(&format!("installed viberdb {} as {}", setup::VERSION, show(&got.path)))?;
    }
    out.line(&format!("its files (documentation) in {}", show(&data)))?;
    out.flush()?;
    if !setup::in_path(&bin) {
        crate::note!("note: {} is not in PATH: add it to the shell settings or run {}", show(&bin), show(&got.path));
    }
    Ok(0)
}

#[expect(clippy::too_many_lines, reason = "R4: the command becomes a Params struct in a file of its own")]
fn run(a: &Cli, out: &mut Out) -> Result<u8> {
    let Some(cmd) = &a.cmd else {
        let e = Cli::command().error(clap::error::ErrorKind::MissingSubcommand, "a command is required");
        let _ = e.print();
        return Ok(1);
    };
    match cmd {
        Cmd::Info => cmd_info(a, out),
        Cmd::Decrypt { output, force } => cmd_decrypt(a, out, output, *force),
        Cmd::Chats { grep, kind, all, limit } => cmd_chats(a, out, grep, *kind, *all, *limit),
        Cmd::Contacts { grep } => cmd_contacts(a, out, grep),
        Cmd::Messages { chat, since, until, last, reactions, files } => {
            cmd_messages(a, out, chat, since, until, *last, *reactions, *files)
        }
        Cmd::Search { text, chat, since, until, limit, meta } => {
            cmd_search(a, out, text, chat, since, until, *limit, *meta)
        }
        Cmd::Attachments { chat, since, until, copy_to, missing } => {
            cmd_attachments(a, out, chat, since, until, copy_to, *missing)
        }
        Cmd::Sql { query } => cmd_sql(a, out, query),
        Cmd::Watch { chat, reactions, since, interval } => cmd_watch(a, out, chat, *reactions, since, *interval),
        Cmd::Events { after, chat, reactions, limit, wait, interval } => {
            let w = watch::Wait { secs: *wait, interval: *interval };
            cmd_events(a, out, after, chat, *reactions, *limit, w)
        }
        Cmd::Backup { dir, no_files, force, check, repair } => {
            cmd_backup(a, out, dir, *no_files, *force, *check, *repair)
        }
        Cmd::Docs { full } => {
            out.line(if *full { bundle::LLMS_FULL } else { bundle::LLMS }.trim_end())?;
            Ok(0)
        }
        Cmd::Install { dir } => cmd_install(out, dir.as_deref()),
        Cmd::Upgrade { version, force } => {
            let u = setup::upgrade(&setup::current_exe()?, version.as_deref(), *force)?;
            // an installed viberdb: the new binary writes its own files (documentation)
            if u.changed && bundle::data_dir().join("VERSION").exists() {
                let dir = u.path.parent().map(show).unwrap_or_default();
                let _ = std::process::Command::new(&u.path).args(["install", "--dir", &dir]).output();
            }
            if u.changed && u.from == u.to {
                out.line(&format!("reinstalled viberdb {} ({})", u.to, show(&u.path)))?;
            } else if u.changed {
                out.line(&format!("viberdb {} -> {} ({})", u.from, u.to, show(&u.path)))?;
            } else if u.from == u.to {
                out.line(&format!("viberdb {} is up to date", u.from))?;
            } else {
                out.line(&format!("viberdb {} is up to date (newest release: {})", u.from, u.to))?;
            }
            Ok(0)
        }
        Cmd::Uninstall { dir, keep_cache } => {
            let bin = setup::bin_dir(dir.as_deref());
            let mut removed = setup::uninstall(&bin, &paths::cache(), *keep_cache)?;
            removed.extend(bundle::remove_data(&bundle::data_dir())?);
            for p in &removed {
                out.line(&format!("removed {}", show(p)))?;
            }
            if removed.is_empty() {
                out.line("nothing to remove")?;
            }
            let exe = setup::current_exe()?;
            if exe.exists() {
                out.flush()?;
                crate::note!("this binary stays: {}", show(&exe));
            }
            Ok(0)
        }
    }
}

#[expect(clippy::print_stdout, reason = "the entry of the program prints --version")]
fn main() -> ExitCode {
    let a = match Cli::try_parse() {
        Ok(a) => a,
        // --help prints to stdout with 0; a wrong or removed argument exits with 1, as every error
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(u8::from(e.use_stderr()));
        }
    };
    setup::remove_stale_old();
    if a.version {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let mut out = Out::new(a.format);
    let r = run(&a, &mut out).and_then(|rc| {
        out.flush()?; // a closed pipe shows up here for short outputs
        Ok(rc)
    });
    match r {
        Ok(rc) => ExitCode::from(rc),
        // the reader (head, less) has gone: stop quietly
        Err(e) if e.is_broken_pipe() => ExitCode::SUCCESS,
        Err(e) => {
            crate::note!("viberdb: {e}");
            ExitCode::from(1)
        }
    }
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

    use crate::history::fixtures::make_db;
    use serde_json::json;
    use std::cell::RefCell;
    use std::io::Write;
    use std::rc::Rc;

    /// A Write that keeps what was written, to look at the output of a command.
    #[derive(Clone, Default)]
    struct Captured(Rc<RefCell<Vec<u8>>>);

    impl Write for Captured {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.borrow_mut().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn attachments_missing_copies_nothing() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir(&downloads).unwrap();
        fs::write(downloads.join("a.jpg"), "jpg").unwrap();
        let db = d.path().join("files.db");
        make_db(
            &db,
            &[
                ("", Some(json!({"fileInfo": {"FileName": "a.jpg"}})), Some("/elsewhere/a.jpg")),
                ("", Some(json!({"fileInfo": {"FileName": "b.jpg"}})), Some("/elsewhere/b.jpg")),
            ],
        );
        let data = Data::open(&db, None).unwrap();
        let att = Attachments::with_dirs(vec![downloads], d.path().join("Thumbnails"));
        let chat = data.resolve_chat("10").unwrap();
        let copy_to = d.path().join("out");
        let buf = Captured::default();
        let mut out = Out::to(Format::Json, Box::new(buf.clone()));
        let rc = attachments(&data, &att, &mut out, &chat, None, None, Some(&show(&copy_to)), true).unwrap();
        out.flush().unwrap();
        assert_eq!(rc, 0);
        let text = String::from_utf8(buf.0.borrow().clone()).unwrap();
        let names: Vec<String> =
            text.lines().map(|l| serde_json::from_str::<Value>(l).unwrap()["file_name"].to_string()).collect();
        assert_eq!(names, ["\"b.jpg\""]);
        assert_eq!(fs::read_dir(&copy_to).unwrap().count(), 0);
    }

    #[test]
    fn copy_to_twice_copies_once() {
        let d = tempfile::tempdir().unwrap();
        let downloads = d.path().join("ViberDownloads");
        fs::create_dir(&downloads).unwrap();
        fs::write(downloads.join("a.jpg"), "jpg").unwrap();
        let db = d.path().join("files.db");
        make_db(&db, &[("", Some(json!({"fileInfo": {"FileName": "a.jpg"}})), Some("/elsewhere/a.jpg"))]);
        let data = Data::open(&db, None).unwrap();
        let att = Attachments::with_dirs(vec![downloads], d.path().join("Thumbnails"));
        let chat = data.resolve_chat("10").unwrap();
        let copy_to = d.path().join("out");
        let copied = || {
            let buf = Captured::default();
            let mut out = Out::to(Format::Json, Box::new(buf.clone()));
            attachments(&data, &att, &mut out, &chat, None, None, Some(&show(&copy_to)), false).unwrap();
            out.flush().unwrap();
            let text = String::from_utf8(buf.0.borrow().clone()).unwrap();
            serde_json::from_str::<Value>(text.trim()).unwrap()["copied_to"].clone()
        };
        let first = copied();
        assert_eq!(copied(), first);
        let mut all = Vec::new();
        for month in fs::read_dir(&copy_to).unwrap() {
            all.extend(fs::read_dir(month.unwrap().path()).unwrap().map(|e| e.unwrap().file_name()));
        }
        assert_eq!(all.len(), 1);
    }

    #[test]
    fn extension_like_splitext() {
        assert_eq!(extension("/a/b.jpg"), ".jpg");
        assert_eq!(extension("/a/.hidden"), "");
        assert_eq!(extension("a.tar.gz"), ".gz");
        assert_eq!(extension("noext"), "");
        assert_eq!(extension(r"C:\Users\john.smith\Documents\ViberDownloads\README"), "");
        assert_eq!(extension(r"C:\Users\john.smith\photo.JPG"), ".JPG");
        assert_eq!(extension(r"x.\..\..\evil"), "", "the sender's name cannot climb directories");
        assert_eq!(extension("x./../../evil"), "");
        assert_eq!(extension("a.b c"), "");
        assert_eq!(extension("archive.verylongextension"), "");
    }
}
