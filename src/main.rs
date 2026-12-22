//! viberdb command line. Run `viberdb --help` or `viberdb <command> --help`.

mod bundle;
// The native decryption (specs/001-native-decryption): see, wal, live and cache are tested on their own
// and not used by the commands yet; the commands move to them in Phase 3 (T008-T009).
#[allow(dead_code)]
mod cache;
mod data;
mod db;
mod decrypt;
mod error;
#[cfg(unix)]
mod fetch;
mod keys;
#[allow(dead_code)]
mod live;
mod net;
mod out;
mod paths;
mod platform;
mod profile;
/// Synthetic SEE databases and WAL journals for the tests, shared with the tests in tests/.
#[cfg(test)]
#[path = "../tests/support/sample.rs"]
mod sample;
#[allow(dead_code)]
mod see;
mod setup;
mod viber;
#[allow(dead_code)]
mod wal;
mod watch;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use serde_json::{Map, Value};

use crate::data::{Attachments, Chat, Cursor, Data, Found, Message, Query, field, has_file, md5_file, parse_time};
use crate::decrypt::{decrypt, unsee};
use crate::error::{Error, IoContext, Result, fail};
use crate::out::{Format, Out, json_line, json_pretty, plain, truthy};
use crate::paths::{abspath, show};
use crate::profile::{Account, Profile};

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
    /// raw hexkey (hex digits), skips the key search
    #[arg(long, value_name = "HEX", global = true)]
    key: Option<String>,
    /// folder with files received in Viber (default: <profile>/ViberDownloads, ~/Documents/ViberDownloads)
    #[arg(long, value_name = "DIR", global = true)]
    downloads: Option<String>,
    /// Viber installation with Qt and the SEE SQLite driver (default /opt/viber or /Applications/Viber.app,
    /// on Linux else the one from get-viber)
    #[arg(long, value_name = "DIR", global = true)]
    viber_dir: Option<String>,
    /// use an already decrypted copy, no profile needed
    #[arg(long, value_name = "FILE", global = true)]
    plain: Option<String>,
    /// decrypt again even if the cache is current
    #[arg(long, global = true)]
    refresh: bool,
    /// reuse a cached copy up to this many seconds old even when Viber changed the database since
    /// (a series of queries against a running Viber); default 0: only a current copy
    #[arg(long, value_name = "SECONDS", global = true, env = "VIBERDB_MAX_AGE")]
    max_age: Option<u64>,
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
    /// write a plain SQLite copy of viber.db
    Decrypt {
        /// output file (default: cache in ~/.cache/viberdb); never inside the Viber profile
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
        /// seconds between two looks at viber.db (a look is a stat of two files)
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
    },
    /// (re)build unsee for --viber-dir
    BuildHelper,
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
    /// remove the installed command, its files and the cache with decrypted copies, unsee and Viber libraries
    Uninstall {
        /// directory of the command (default $XDG_BIN_HOME or ~/.local/bin)
        #[arg(long, value_name = "DIR")]
        dir: Option<String>,
        /// keep ~/.cache/viberdb
        #[arg(long)]
        keep_cache: bool,
    },
    /// download the latest Viber .deb and unpack the libraries viberdb needs into ~/.cache/viberdb/viber
    /// (when Viber is not installed)
    GetViber {
        /// download again even if the latest one is here
        #[arg(long)]
        force: bool,
    },
}

/// The opened data with what it came from; profile and account are None for --plain.
struct Opened {
    data: Data,
    profile: Option<Profile>,
    account: Option<Account>,
    path: PathBuf,
    meta: Map<String, Value>,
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

    /// --viber-dir / VIBER_DIR as given, else installed Viber, else the one from `viberdb get-viber`.
    fn given_viber_dir(&self) -> Option<String> {
        self.viber_dir.clone().or_else(|| env::var("VIBER_DIR").ok()).filter(|d| !d.is_empty())
    }

    fn viber_dir_or_default(&self) -> PathBuf {
        self.given_viber_dir().map(PathBuf::from).unwrap_or_else(viber::default_dir)
    }

    fn viber_dir(&self) -> Result<PathBuf> {
        let d = self.viber_dir_or_default();
        if !viber::has_driver(&d) {
            let hint = if d == viber::installed() && self.given_viber_dir().is_none() {
                "install Viber Desktop or run `viberdb get-viber`"
            } else {
                "it is not a Viber installation"
            };
            return fail(format!("no Viber SQLite driver in {}: {hint}", d.display()));
        }
        Ok(d)
    }

    /// --key as given, checked: hex digits only, an even number of them.
    fn key(&self) -> Result<Option<&str>> {
        match self.key.as_deref().filter(|k| !k.is_empty()) {
            None => Ok(None),
            Some(k) if k.len() % 2 == 0 && k.chars().all(|c| c.is_ascii_hexdigit()) => Ok(Some(k)),
            Some(_) => fail("--key must be a hex string with an even number of digits"),
        }
    }

    fn open(&self) -> Result<Opened> {
        self.open_with(self.max_age.unwrap_or(0))
    }

    /// open() with a cached copy up to `max_age` seconds old.
    fn open_with(&self, max_age: u64) -> Result<Opened> {
        let key = self.key()?;
        if let Some(plain) = &self.plain {
            let mut meta = Map::new();
            meta.insert("source".into(), Value::from(plain.clone()));
            meta.insert("cached".into(), Value::Bool(true));
            // the owner of a plain copy is the contact with the --account phone (default: contact 1)
            let owner = self.account.as_deref().map(|a| a.trim_start_matches('+'));
            let data = Data::open(Path::new(plain), owner)?;
            return Ok(Opened { data, profile: None, account: None, path: PathBuf::from(plain), meta });
        }
        let prof = self.profile()?;
        let acc = prof.account(self.account.as_deref())?;
        let d = decrypt(&prof, &acc, None, &self.viber_dir()?, key, self.refresh, max_age)?;
        let data = Data::open(&d.path, Some(&acc.id))?;
        Ok(Opened { data, profile: Some(prof), account: Some(acc), path: d.path, meta: d.meta })
    }
}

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
fn cmd_info(a: &Cli, out: &mut Out) -> Result<u8> {
    let s = &a.src;
    let mut info = Map::new();
    if let Some(plain) = &s.plain {
        info.insert("plain".into(), Value::from(show(&abspath(plain))));
    } else {
        let prof = s.profile()?;
        let vdir = s.viber_dir_or_default();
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
        info.insert("viber_dir".into(), Value::from(show(&vdir)));
        info.insert("viber_found".into(), Value::Bool(viber::has_driver(&vdir)));
        info.insert("viber_downloaded".into(), viber::downloaded_version(&vdir).unwrap_or(Value::Null));
        info.insert("unsee".into(), Value::from(decrypt::unsee_source(&vdir)));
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
                        out.line(&format!(
                            "account     : {} {} default={} viber.db={}",
                            plain(&acc["id"]),
                            plain(&acc["nick"]),
                            plain(&acc["default"]),
                            plain(&acc["has_db"])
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
    Ok(if info.contains_key("error") { 1 } else { 0 })
}

fn info_counts(s: &Source) -> Result<Map<String, Value>> {
    let o = s.open()?;
    let c = &o.data.con;
    let one = |sql: &str| -> Result<Value> { Ok(c.query_row(sql, [], |r| r.get_ref(0).map(db::json))?) };
    let mut m = Map::new();
    if let Some(acc) = &o.account {
        m.insert("account".into(), Value::from(acc.id.clone()));
    }
    m.insert("decrypted".into(), Value::from(show(&o.path)));
    m.insert("key_scheme".into(), o.meta.get("key_scheme").cloned().unwrap_or(Value::Null));
    m.insert("cached".into(), o.meta.get("cached").cloned().unwrap_or(Value::Null));
    m.insert("events".into(), one("select count(*) from Events")?);
    m.insert("chats".into(), one("select count(*) from ChatInfo")?);
    m.insert("contacts".into(), one("select count(*) from Contact")?);
    m.insert("last_event".into(), one("select datetime(max(TimeStamp)/1000,'unixepoch','localtime') from Events")?);
    Ok(m)
}

fn cmd_decrypt(a: &Cli, out: &mut Out, output: &Option<String>, force: bool) -> Result<u8> {
    let s = &a.src;
    let key = s.key()?;
    let prof = s.profile()?;
    let acc = prof.account(s.account.as_deref())?;
    let target = output.as_deref().map(abspath);
    if let Some(t) = &target {
        decrypt::check_output(&prof, t, force)?;
    }
    let d = decrypt(&prof, &acc, target, &s.viber_dir()?, key, true, 0)?;
    out.line(&show(&d.path))?;
    out.flush()?;
    crate::note!("key scheme: {}", plain(d.meta.get("key_scheme").unwrap_or(&Value::Null)));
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

#[allow(clippy::too_many_arguments)]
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
    let att = match (&o.profile, &o.account) {
        (Some(p), Some(acc)) if files => Some(Attachments::new(p, acc)),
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

fn cmd_events(
    a: &Cli,
    out: &mut Out,
    after: &Option<String>,
    chats: &[String],
    reactions: bool,
    limit: Option<usize>,
) -> Result<u8> {
    let o = a.src.open()?;
    let ids = chat_ids(&o.data, chats)?;
    let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
    let (mut records, mut cursor) = match after.as_deref().filter(|s| !s.is_empty()) {
        None => (Vec::new(), o.data.cursor()?),
        Some(s) => match Cursor::parse(s) {
            Some(c) => watch::after(&o.data, c, &f)?,
            None => return fail(format!("bad cursor '{s}': use the `cursor` of an earlier events or watch")),
        },
    };
    if let Some(n) = limit.filter(|&n| n > 0 && n < records.len()) {
        records.truncate(n);
        cursor = Cursor::parse(field(&records[n - 1], "cursor")).unwrap_or(cursor);
    }
    for r in &records {
        out.row(r, &fmt_event(r))?;
    }
    // the cursor to pass next time: the last line (in tsv, where rows have the columns of the header,
    // on stderr)
    if a.format == Format::Tsv {
        crate::note!("cursor {cursor}");
    } else {
        let mut c = Map::new();
        c.insert("event".into(), Value::from("cursor"));
        c.insert("cursor".into(), Value::from(cursor.to_string()));
        out.row(&c, &format!("cursor {cursor}"))?;
    }
    Ok(0)
}

fn cmd_watch(
    a: &Cli,
    out: &mut Out,
    chats: &[String],
    reactions: bool,
    since: &Option<String>,
    interval: f64,
) -> Result<u8> {
    if a.src.plain.is_some() {
        return fail("watch follows a Viber profile; a plain copy does not change (events --after reads it)");
    }
    let prof = a.src.profile()?;
    let acc = prof.account(a.src.account.as_deref())?;
    // always a current copy: --max-age would only delay the events
    let open = || a.src.open_with(0).map(|o| o.data);
    let state = || decrypt::source_state(&acc.db);
    let mut seen = state();
    let data = open()?;
    let ids = chat_ids(&data, chats)?;
    let f = watch::Follow { chat_ids: ids.as_deref(), reactions };
    let mut cursor = data.cursor()?;
    match since
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| watch::parse_since(s, chrono::Utc::now().timestamp_millis()))
    {
        None => {}
        Some(Err(e)) => return Err(e),
        Some(Ok(watch::Since::Cursor(c))) => {
            let (records, c) = watch::after(&data, c, &f)?;
            for r in &records {
                out.row(r, &fmt_event(r))?;
            }
            cursor = c;
        }
        Some(Ok(watch::Since::Time(t))) => {
            let q = Query { chat_ids: f.chat_ids, since: Some(t), reactions, ..Default::default() };
            data.messages(&q, |m| {
                let r = watch::record(watch::kind(&m), cursor, m);
                out.row(&r, &fmt_event(&r))?;
                Ok(())
            })?;
        }
    }
    let mut deletions = watch::Deletions::default();
    deletions.update(&data, &f, cursor)?;
    drop(data); // the cached copy may be replaced meanwhile (on Windows not while it is open)
    out.flush()?;
    crate::note!("viberdb: watching from cursor {cursor}; Ctrl+C stops");
    let pause = watch::interval(interval);
    loop {
        std::thread::sleep(pause);
        let now = state();
        if now == seen {
            continue;
        }
        let data = match open() {
            Ok(d) => d,
            Err(e) => {
                crate::note!("viberdb: {e} (trying again)");
                continue;
            }
        };
        seen = now;
        let (records, c) = watch::after(&data, cursor, &f)?;
        cursor = c;
        let gone = deletions.update(&data, &f, cursor)?;
        drop(data);
        for r in records.iter().chain(&gone) {
            out.row(r, &fmt_event(r))?;
        }
        out.flush()?;
    }
}

#[allow(clippy::too_many_arguments)]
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

/// The extension of a file name with its dot: only letters and digits (at most 10), so that a name the
/// sender chose cannot add directories to a copy; "" otherwise. Both / and \\ separate directories, and
/// leading dots of the name (hidden files) do not count.
fn extension(p: &str) -> &str {
    let base = p.rsplit(['/', '\\']).next().unwrap_or(p);
    let stripped = base.trim_start_matches('.');
    let ext = match stripped.rfind('.') {
        Some(i) => &stripped[i..],
        None => return "",
    };
    let body = &ext[1..];
    if !body.is_empty() && body.len() <= 10 && body.chars().all(|c| c.is_ascii_alphanumeric()) { ext } else { "" }
}

/// Copy contents, permissions and modification time.
fn copy2(from: &Path, to: &Path) -> Result<()> {
    fs::copy(from, to).at(from)?;
    if let Ok(mtime) = fs::metadata(from).and_then(|m| m.modified()) {
        let _ = fs::File::options().write(true).open(to).and_then(|f| f.set_modified(mtime));
    }
    Ok(())
}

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
    let (Some(prof), Some(acc)) = (&o.profile, &o.account) else {
        return fail("attachments need a profile: the files are found next to it (not with --plain)");
    };
    let chat = o.data.resolve_chat(chat)?;
    let att = Attachments::new(prof, acc);
    attachments(&o.data, &att, out, &chat, time_arg(since)?, time_arg(until)?, copy_to.as_deref(), missing)
}

#[allow(clippy::too_many_arguments)]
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
        let vals: Vec<Value> = (0..cols.len()).map(|i| r.get_ref(i).map(db::json)).collect::<rusqlite::Result<_>>()?;
        let mut d = Map::new();
        for (c, v) in cols.iter().zip(&vals) {
            d.insert(c.clone(), v.clone());
        }
        let text: Vec<String> = vals.iter().map(|v| if v.is_null() { String::new() } else { plain(v) }).collect();
        out.row(&d, &text.join("|"))?;
    }
    Ok(0)
}

fn cmd_install(out: &mut Out, dir: Option<&str>) -> Result<u8> {
    let bin = setup::bin_dir(dir);
    let got = setup::install(&setup::current_exe()?, &bin)?;
    let data = bundle::data_dir();
    bundle::write_data(&data, &crate::decrypt::source_sha())?;
    if got.already {
        out.line(&format!("viberdb {} is installed as {}", setup::VERSION, show(&got.path)))?;
    } else {
        out.line(&format!("installed viberdb {} as {}", setup::VERSION, show(&got.path)))?;
    }
    out.line(&format!("its files (viberdb-unsee, documentation) in {}", show(&data)))?;
    out.flush()?;
    if !setup::in_path(&bin) {
        crate::note!("note: {} is not in PATH: add it to the shell settings or run {}", show(&bin), show(&got.path));
    }
    if !viber::has_driver(&viber::default_dir()) {
        crate::note!("note: Viber is not installed: run viberdb get-viber");
    }
    Ok(0)
}

fn run(a: &Cli, out: &mut Out) -> Result<u8> {
    let Some(cmd) = &a.cmd else {
        let mut c = Cli::command();
        c.error(clap::error::ErrorKind::MissingSubcommand, "a command is required").exit();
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
        Cmd::Events { after, chat, reactions, limit } => cmd_events(a, out, after, chat, *reactions, *limit),
        Cmd::BuildHelper => {
            out.line(&show(&unsee(&a.src.viber_dir()?, true)?))?;
            Ok(0)
        }
        Cmd::Docs { full } => {
            out.line(if *full { bundle::LLMS_FULL } else { bundle::LLMS }.trim_end())?;
            Ok(0)
        }
        Cmd::Install { dir } => cmd_install(out, dir.as_deref()),
        Cmd::Upgrade { version, force } => {
            let u = setup::upgrade(&setup::current_exe()?, version.as_deref(), *force)?;
            // an installed viberdb: the new binary writes its own files (unsee, documentation)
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
            let mut removed = setup::uninstall(&bin, &setup::cache(), *keep_cache)?;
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
        #[cfg(not(unix))]
        Cmd::GetViber { .. } => {
            fail("get-viber downloads the Linux package of Viber; install Viber Desktop from viber.com here")
        }
        #[cfg(unix)]
        Cmd::GetViber { force } => {
            let got = fetch::get_viber(*force)?;
            let state = if got.downloaded { "downloaded" } else { "up to date" };
            out.line(&format!("{}\t{}\t{state}", show(&got.dir), got.version))?;
            if viber::has_driver(&viber::installed()) {
                out.flush()?;
                crate::note!(
                    "note: {} is installed and is used by default; pass --viber-dir {} to use this one",
                    show(&viber::installed()),
                    show(&got.dir)
                );
            }
            Ok(0)
        }
    }
}

fn main() -> ExitCode {
    let a = Cli::parse();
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

    use crate::data::fixtures::make_db;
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
