//! Golden outputs: the built binary on synthetic histories of every schema (tests/support/history.rs) and on
//! a synthetic encrypted profile, each reading command in text, tsv and json, compared byte for byte with
//! tests/golden/<group>/<case>.<format> (stdout, then stderr and the exit code when there are any).
//! `VIBERDB_BLESS=1 cargo test --test golden` writes the files anew; review their diff.
//!
//! Unix only: the local time is UTC through TZ, which Windows does not read. The temporary directory, the
//! time of a sync and the owner of the profile are replaced by marks.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[path = "support/history.rs"]
mod history;
#[allow(dead_code, reason = "only the key of a machine id")]
#[path = "../src/store/keys.rs"]
mod keys;
#[path = "support/sample.rs"]
mod sample;

use history::Schema;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");
const FORMATS: [&str; 3] = ["text", "tsv", "json"];
const ALL: &[&str] = &FORMATS;

/// Synthetic data is of 2025; a time from 2026 on is when the test ran.
const NOW_FROM: &str = "2026-01-01";
const NOW_MS_FROM: i64 = 1767225600000;

/// The outputs of one group, checked against (or, with VIBERDB_BLESS=1, written into) tests/golden/<group>.
struct Golden {
    dir: PathBuf,
    tmp: Vec<String>,
    bless: bool,
    failed: Vec<String>,
}

impl Golden {
    fn new(group: &str, tmp: &Path) -> Golden {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden").join(group);
        let mut tmps = vec![tmp.to_string_lossy().into_owned()];
        if let Ok(c) = tmp.canonicalize() {
            tmps.insert(0, c.to_string_lossy().into_owned());
        }
        let bless = std::env::var_os("VIBERDB_BLESS").is_some_and(|v| v == "1");
        Golden { dir, tmp: tmps, bless, failed: Vec::new() }
    }

    fn check(&mut self, name: &str, got: &str) {
        let got = self.normalize(got);
        let path = self.dir.join(name);
        if self.bless {
            fs::create_dir_all(&self.dir).unwrap();
            if fs::read_to_string(&path).ok().as_deref() != Some(got.as_str()) {
                fs::write(&path, &got).unwrap();
            }
            return;
        }
        let want = fs::read_to_string(&path).unwrap_or_default();
        if want != got {
            let line = want
                .lines()
                .zip(got.lines())
                .position(|(a, b)| a != b)
                .unwrap_or(want.lines().count().min(got.lines().count()));
            self.failed.push(format!(
                "{}: differs at line {}:\n  want: {:?}\n  got:  {:?}",
                path.display(),
                line + 1,
                want.lines().nth(line).unwrap_or("<end>"),
                got.lines().nth(line).unwrap_or("<end>")
            ));
        }
    }

    fn normalize(&self, s: &str) -> String {
        let mut s = s.to_string();
        for t in &self.tmp {
            s = s.replace(t.as_str(), "<TMP>");
        }
        s = s.replace(env!("CARGO_PKG_VERSION"), "<VERSION>");
        for key in ["owner", "machine"] {
            s = mask_field(&s, key);
        }
        now_marks(&s)
    }

    fn finish(self) {
        assert!(
            self.failed.is_empty(),
            "golden outputs differ (VIBERDB_BLESS=1 cargo test --test golden writes them anew):\n{}",
            self.failed.join("\n")
        );
    }
}

/// The value of a field that depends on the machine (the OS user, the host name) -> <KEY>, in the text of
/// `info` ("owner       : x") and in JSON ("owner":"x", "owner": "x").
fn mask_field(s: &str, key: &str) -> String {
    let mark = format!("<{}>", key.to_uppercase());
    let text = format!("{key:12}: ");
    let mut out: Vec<String> = Vec::new();
    for line in s.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix(&text) {
            out.push(format!("{text}{mark}{}", if rest.ends_with('\n') { "\n" } else { "" }));
            continue;
        }
        let mut l = line.to_string();
        for head in [format!("\"{key}\":\""), format!("\"{key}\": \"")] {
            if let Some(at) = l.find(&head) {
                let start = at + head.len();
                if let Some(len) = l[start..].find('"') {
                    l.replace_range(start..start + len, &mark);
                }
            }
        }
        out.push(l);
    }
    out.concat()
}

/// Times of the run ("YYYY-MM-DD HH:MM:SS" or with a T, from NOW_FROM on) -> <NOW>; epoch ms of the run ->
/// <NOW_MS>.
fn now_marks(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if let Some(n) = time_at(s, i) {
            out.push_str("<NOW>");
            i += n;
            continue;
        }
        let digits = b[i..].iter().take_while(|c| c.is_ascii_digit()).count();
        let boundary = i == 0 || !b[i - 1].is_ascii_digit();
        if boundary && digits == 13 && s[i..i + 13].parse::<i64>().is_ok_and(|ms| ms >= NOW_MS_FROM) {
            out.push_str("<NOW_MS>");
            i += 13;
            continue;
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// The length of a time of the run at byte `i`: date, ' ' or 'T', time, an optional fraction and offset.
fn time_at(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    let shape = "dddd-dd-dd_dd:dd:dd";
    if b.len() < i + shape.len() || !s.is_char_boundary(i + 10) {
        return None;
    }
    for (k, c) in shape.bytes().enumerate() {
        let x = b[i + k];
        let ok = match c {
            b'd' => x.is_ascii_digit(),
            b'_' => x == b' ' || x == b'T',
            _ => x == c,
        };
        if !ok {
            return None;
        }
    }
    if &s[i..i + 10] < NOW_FROM {
        return None;
    }
    let mut n = shape.len();
    let rest = |n: usize| b.get(i + n).copied();
    if rest(n) == Some(b'.') {
        n += 1;
        while rest(n).is_some_and(|c| c.is_ascii_digit()) {
            n += 1;
        }
    }
    if rest(n) == Some(b'Z') {
        n += 1;
    } else if matches!(rest(n), Some(b'+' | b'-')) && b.len() >= i + n + 6 && b[i + n + 3] == b':' {
        n += 6;
    }
    Some(n)
}

/// stdout, then stderr and the exit code when there are any.
fn output(cmd: &mut Command) -> String {
    let r = cmd.output().unwrap();
    let mut s = String::from_utf8(r.stdout).unwrap();
    let err = String::from_utf8(r.stderr).unwrap();
    if !err.is_empty() {
        s += "--- stderr\n";
        s += &err;
    }
    let rc = r.status.code().unwrap_or(-1);
    if rc != 0 {
        s += &format!("--- exit {rc}\n");
    }
    s
}

/// viberdb with the local time UTC, HOME and the cache in the temporary directory.
fn viberdb(tmp: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(BIN);
    c.args(args)
        .env("TZ", "UTC")
        .env("HOME", tmp)
        .env("XDG_CACHE_HOME", tmp.join("cache"))
        .env("XDG_CONFIG_HOME", tmp.join("config"))
        // the same path on every platform (macOS keeps the config under ~/Library otherwise)
        .env("VIBERDB_CONFIG", tmp.join("config/viberdb/config.toml"))
        .env("XDG_BIN_HOME", tmp.join("bin"))
        .env_remove("VIBERDB_MAX_AGE");
    c
}

/// A case: its name, the formats it runs in, the arguments after the global ones.
type Case<'a> = (&'a str, &'a [&'a str], Vec<&'a str>);

fn run_cases(g: &mut Golden, tmp: &Path, global: &[&str], cases: &[Case<'_>]) {
    for (name, formats, args) in cases {
        for f in *formats {
            let all = [global, &["--format", f], args.as_slice()].concat();
            g.check(&format!("{name}.{f}"), &output(&mut viberdb(tmp, &all)));
        }
    }
}

/// The reading commands on a plain copy of each schema.
#[test]
fn plain_copy_of_each_schema() {
    for schema in Schema::ALL {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        history::write(&db, schema);
        let mut g = Golden::new(&format!("plain-{}", schema.number()), d.path());
        let cases = [listing_cases(), search_cases(), error_cases()].concat();
        let plain = db.to_str().unwrap().to_string();
        run_cases(&mut g, d.path(), &["--plain", &plain], &cases);
        g.finish();
    }
}

/// The schemas of Viber 13.9-26.8 (spec 016 FR-004, FR-008): every reading command prints what it prints on
/// schema 69 - the history tables are the same, the columns that differ are not read; `info` names the schema.
#[test]
fn old_schemas_read_like_69() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    let plain = db.to_str().unwrap().to_string();
    let cases: Vec<Case<'_>> =
        [listing_cases(), search_cases(), error_cases()].concat().into_iter().filter(|c| c.0 != "info").collect();
    let outputs = |schema: Schema| -> Vec<String> {
        let _ = fs::remove_file(&db);
        history::write(&db, schema);
        let mut out = Vec::new();
        for (name, formats, args) in &cases {
            for f in *formats {
                let all = [&["--plain", plain.as_str(), "--format", f][..], args.as_slice()].concat();
                out.push(format!("{name}.{f}\n{}", output(&mut viberdb(d.path(), &all))));
            }
        }
        out
    };
    let of_69 = outputs(Schema::S69);
    for schema in Schema::OLD {
        let got = outputs(schema);
        for (a, b) in got.iter().zip(&of_69) {
            assert_eq!(a, b, "schema {}", schema.name());
        }
        let mut g = Golden::new(&format!("old-{}", schema.name()), d.path());
        run_cases(&mut g, d.path(), &["--plain", &plain], &[("info", ALL, vec!["info"])]);
        g.finish();
    }
}

/// A profile of each old schema in each format it occurs in (plain; SEE with a reserve of 12 and 0 from Viber
/// 21.6, schema 40): it reads like a profile of 69, `info` names the schema and the format, and its backup
/// copy reads like the profile (spec 016 FR-005, FR-008).
#[cfg(target_os = "linux")]
#[test]
fn profiles_of_old_schemas_in_their_formats() {
    let json = |d: &Path, global: &[&str], args: &[&str]| -> Vec<u8> {
        let r = viberdb(d, &[global, &["--format", "json"], args].concat()).output().unwrap();
        assert!(r.status.success(), "{args:?}: {}", String::from_utf8_lossy(&r.stderr));
        r.stdout
    };
    for format in [Format::Plain, Format::See, Format::See0] {
        let d69 = tempfile::tempdir().unwrap();
        let p69 = profile_as(d69.path(), Schema::S69, format).to_str().unwrap().to_string();
        let reads = |d: &Path, p: &str| -> Vec<Vec<u8>> {
            [&["chats", "--all"][..], &["messages", "Alice", "--reactions"], &["search", "e"], &["contacts"]]
                .iter()
                .map(|args| json(d, &["--profile", p], args))
                .collect()
        };
        let of_69 = reads(d69.path(), &p69);
        for schema in Schema::OLD.into_iter().filter(|s| format == Format::Plain || s.can_be_encrypted()) {
            let d = tempfile::tempdir().unwrap();
            let p = profile_as(d.path(), schema, format).to_str().unwrap().to_string();
            let name = schema.name();
            assert_eq!(reads(d.path(), &p), of_69, "schema {name}");
            let info: serde_json::Value =
                serde_json::from_slice(&json(d.path(), &["--profile", &p], &["info"])).unwrap();
            let (db_format, reserve) = match format {
                Format::Plain => ("plain", 0),
                Format::See => ("see", 12),
                Format::See0 => ("see", 0),
            };
            let shown = name.parse::<i64>().map_or_else(|_| serde_json::json!(name), |n| serde_json::json!(n));
            assert_eq!((&info["schema_version"], info["schema_described"].as_bool()), (&shown, Some(true)), "{info}");
            assert_eq!((info["db_format"].as_str(), info["page_reserve"].as_i64()), (Some(db_format), Some(reserve)));
            let copy = d.path().join("copy");
            fs::create_dir_all(&copy).unwrap();
            let copy = copy.to_str().unwrap();
            json(d.path(), &["--profile", &p], &["backup", copy]);
            let on_copy: Vec<Vec<u8>> = [&["chats", "--all"][..], &["messages", "Alice", "--reactions"]]
                .iter()
                .map(|args| json(d.path(), &["--backup", copy], args))
                .collect();
            assert_eq!(on_copy, of_69[..2], "the backup copy of schema {name}");
        }
    }
}

/// The listing commands on a plain copy.
fn listing_cases() -> Vec<Case<'static>> {
    vec![
        ("info", ALL, vec!["info"]),
        ("chats", ALL, vec!["chats"]),
        ("chats-all", ALL, vec!["chats", "--all"]),
        ("chats-grep", ALL, vec!["chats", "--all", "--kind", "direct", "--grep", "+375 00 000-00-03"]),
        ("chats-grep-phone", ALL, vec!["chats", "--all", "--grep", "8 029 123-45-67"]),
        ("chats-grep-name", ALL, vec!["chats", "--all", "--grep", "петр"]),
        ("chats-grep-member", ALL, vec!["chats", "--all", "--grep", "bobby"]),
        ("chats-limit", ALL, vec!["chats", "--kind", "group", "--limit", "1"]),
        ("contacts", ALL, vec!["contacts"]),
        ("contacts-id", ALL, vec!["contacts", "--id", "6"]),
        ("contacts-grep", ALL, vec!["contacts", "--grep", "карл"]),
        ("contacts-grep-phone", ALL, vec!["contacts", "--grep", "(029) 123 45 67"]),
        ("contacts-grep-client", ALL, vec!["contacts", "--grep", "BOB"]),
        ("contacts-grep-digits", ALL, vec!["contacts", "--grep", "05"]),
        ("contacts-grep-hidden", ALL, vec!["contacts", "--grep", "+375 00 000 00 04"]),
        ("contacts-phones", ALL, vec!["--phones", "contacts"]),
        ("chats-phones", ALL, vec!["--phones", "chats", "--all"]),
        ("messages-phones", ALL, vec!["--phones", "messages", "30"]),
        ("messages", ALL, vec!["messages", "Alice", "--reactions"]),
        ("messages-group", ALL, vec!["messages", "Family", "--reactions"]),
        ("messages-last", ALL, vec!["messages", "30", "--last", "2"]),
        ("messages-time", ALL, vec!["messages", "70", "--since", "2025-12-06 06:07", "--until", "2025-12-06 06:09"]),
        ("messages-files", ALL, vec!["messages", "70", "--files"]),
        ("events", ALL, vec!["events", "--after", "0.0.0", "--reactions"]),
        ("events-chat", ALL, vec!["events", "--after", "5.0.0", "--chat", "Family", "--limit", "2", "--reactions"]),
        ("events-end", ALL, vec!["events"]),
        ("sql", ALL, vec!["sql", "select ChatID, Name, Flags from ChatInfo order by ChatID"]),
    ]
}

/// `search` with its filters, patterns and outputs.
fn search_cases() -> Vec<Case<'static>> {
    vec![
        ("search", ALL, vec!["search", "ПРИВЕТ"]),
        ("search-info", ALL, vec!["search", "example", "--limit", "5"]),
        ("search-meta", ALL, vec!["search", "fileinfo", "--meta", "--chat", "Alice"]),
        ("search-from", ALL, vec!["search", "--from", "alice", "--type", "photo,file"]),
        ("search-from-me", ALL, vec!["search", "--from", "me", "--limit", "3"]),
        ("search-kind", ALL, vec!["search", "e", "--kind", "group"]),
        ("search-type", ALL, vec!["search", "--type", "unknown", "--type", "type99", "--chat", "Alice"]),
        ("search-deleted", ALL, vec!["search", "--deleted"]),
        ("search-fields", ALL, vec!["search", "o", "--chat", "Alice"]),
        ("messages-deleted", ALL, vec!["messages", "Alice", "--deleted"]),
        ("search-word", ALL, vec!["search", "SECOND LINE", "--word"]),
        ("search-word-part", &["text"], vec!["search", "hell", "--word"]),
        ("search-regex", ALL, vec!["search", "--regex", r"^h.l+o|\bpre"]),
        ("search-regex-word", &["text"], vec!["search", "--regex", "--word", "here|yo!?"]),
        ("search-forms", ALL, vec!["search", "lines", "--forms"]),
        ("search-forms-ru", &["text"], vec!["search", "приветы", "--forms"]),
        ("search-fuzzy", ALL, vec!["search", "helo", "--fuzzy"]),
        ("search-context", ALL, vec!["search", "look", "--context", "2"]),
        (
            "search-context-join",
            ALL,
            vec!["search", "hello|look", "--regex", "--context-before", "1", "--context-after", "1"],
        ),
        ("search-context-blocks", ALL, vec!["search", "yo|look", "--regex", "--context", "1"]),
        (
            "search-context-filter",
            &["text"],
            vec!["search", "--type", "file", "--chat", "Карл", "--context-before", "1"],
        ),
        ("search-oldest", ALL, vec!["search", "e", "--chat", "Family", "--oldest"]),
        ("search-summary", ALL, vec!["search", "e", "--summary"]),
        ("search-summary-limit", &["text"], vec!["search", "e", "--summary", "--limit", "2"]),
    ]
}

/// Errors in text.
fn error_cases() -> Vec<Case<'static>> {
    vec![
        ("errors", &["text"], vec!["messages", "fam"]),
        ("errors-none", &["text"], vec!["messages", "nobody"]),
        ("errors-attachments", &["text"], vec!["attachments", "10"]),
        ("errors-watch", &["text"], vec!["watch"]),
        ("errors-sql", &["text"], vec!["sql", "delete from Events"]),
        ("errors-time", &["text"], vec!["messages", "10", "--since", "06.12.2025"]),
        ("errors-cursor", &["text"], vec!["events", "--after", "1.2"]),
        ("errors-search-none", &["text"], vec!["search"]),
        ("errors-type", &["text"], vec!["search", "--type", "reaction"]),
        ("errors-from", &["text"], vec!["search", "--from", "e"]),
        ("errors-from-none", &["text"], vec!["search", "--from", "nobody"]),
        ("errors-regex", &["text"], vec!["search", "--regex", "a(b"]),
        ("errors-regex-empty", &["text"], vec!["search", "--regex", "x*"]),
        ("errors-pattern", &["text"], vec!["search", "x", "--regex", "--forms"]),
        ("errors-pattern-text", &["text"], vec!["search", "--fuzzy", "--chat", "Alice"]),
        ("errors-summary", &["text"], vec!["search", "e", "--summary", "--context", "1"]),
    ]
}

/// The help of the program and of each command: the names, options and texts of clap.
#[test]
fn help_of_each_command() {
    let d = tempfile::tempdir().unwrap();
    let mut g = Golden::new("help", d.path());
    g.check("viberdb.text", &output(&mut viberdb(d.path(), &["--help"])));
    g.check("none.text", &output(&mut viberdb(d.path(), &[])));
    for cmd in [
        "info",
        "decrypt",
        "chats",
        "contacts",
        "messages",
        "search",
        "attachments",
        "sql",
        "watch",
        "events",
        "backup",
        "docs",
        "install",
        "upgrade",
        "uninstall",
        "mcp",
    ] {
        g.check(&format!("{cmd}.text"), &output(&mut viberdb(d.path(), &[cmd, "--help"])));
    }
    g.finish();
}

#[cfg(target_os = "linux")]
const PHONE: &str = "375000000001";
#[cfg(target_os = "linux")]
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";
#[cfg(target_os = "linux")]
const TIMESTAMP: &str = "1700000000";

/// A profile with config.db, the encrypted history of `schema`, the machine id of its machine, a downloaded
/// photo, the report under another name (found by md5) and the thumbnail of the clip.
#[cfg(target_os = "linux")]
fn profile(dir: &Path, schema: Schema) -> PathBuf {
    profile_as(dir, schema, Format::See)
}

/// The format of viber.db (spec 016): SEE with a reserve of 12, SEE with reserve 0 (converted in place
/// from an open database), open.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy, PartialEq)]
enum Format {
    See,
    See0,
    Plain,
}

#[cfg(target_os = "linux")]
fn profile_as(dir: &Path, schema: Schema, format: Format) -> PathBuf {
    let profile = dir.join("ViberPC");
    let account = profile.join(PHONE);
    fs::create_dir_all(account.join("Thumbnails")).unwrap();
    rusqlite::Connection::open(profile.join("config.db"))
        .unwrap()
        .execute_batch(&format!(
            "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
             insert into Accounts values ('{PHONE}', 'Me', {TIMESTAMP}, 1);"
        ))
        .unwrap();
    fs::write(profile.join("machine-id"), format!("{MACHINE_ID}\n")).unwrap();
    let downloads = profile.join("ViberDownloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(downloads.join("photo.jpg"), "photo").unwrap();
    fs::write(downloads.join("renamed.pdf"), "report!").unwrap();
    fs::write(account.join("Thumbnails").join("thumb-22.jpg"), "thumb").unwrap();
    let plain = dir.join("source.db");
    let reserve = if format == Format::See { sample::RESERVE } else { 0 };
    sample::plain_db_with_reserve(&plain, 4096, reserve, &history::sql(schema));
    let key = sample::key_of_hexkey(&keys::machine_id_key(MACHINE_ID, TIMESTAMP));
    let bytes = fs::read(&plain).unwrap();
    let live = if format == Format::Plain { bytes } else { sample::encrypt_db_reserve(&key, &bytes, reserve) };
    sample::write_live(&account, &live, None);
    profile
}

/// An open schema 69 database and one encrypted with reserve 0 read as the usual one (spec 016 T009).
#[cfg(target_os = "linux")]
#[test]
fn profiles_of_schema_69_in_old_formats() {
    for (format, name) in [(Format::Plain, "plain"), (Format::See0, "see0")] {
        let d = tempfile::tempdir().unwrap();
        let p = profile_as(d.path(), Schema::S69, format).to_str().unwrap().to_string();
        let mut g = Golden::new(&format!("format-{name}"), d.path());
        let cases: Vec<Case<'_>> = vec![
            ("info", ALL, vec!["info"]),
            ("chats", &["json"], vec!["chats"]),
            ("messages", &["json"], vec!["messages", "Alice"]),
        ];
        run_cases(&mut g, d.path(), &["--profile", &p], &cases);
        g.finish();
        // the backup copy of such a profile reads like the profile (it failed with "unexpected end of file")
        let copy = d.path().join("copy");
        fs::create_dir_all(&copy).unwrap();
        let copy = copy.to_str().unwrap();
        let r = viberdb(d.path(), &["--profile", &p, "backup", copy]).output().unwrap();
        assert!(r.status.success(), "{name}: {}", String::from_utf8_lossy(&r.stderr));
        let chats =
            |src: &[&str]| viberdb(d.path(), &[src, &["--format", "json", "chats"]].concat()).output().unwrap().stdout;
        assert_eq!(chats(&["--backup", copy]), chats(&["--profile", &p]), "{name}");
    }
}

/// The JSON Lines of each chat of an export and its layout; with VIBERDB_EXPORT_KEEP=DIR the export is
/// also copied there to look at it in a browser.
#[cfg(target_os = "linux")]
fn check_export(g: &mut Golden, exp: &Path) {
    let mut chats: Vec<PathBuf> =
        fs::read_dir(exp).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    chats.sort();
    for chat in &chats {
        let id = chat.file_name().unwrap().to_string_lossy().to_string();
        g.check(&format!("export-{id}.jsonl"), &fs::read_to_string(chat.join("messages.jsonl")).unwrap());
        let mut names: Vec<String> =
            walk(chat).iter().map(|p| p.strip_prefix(chat).unwrap().to_string_lossy().replace('\\', "/")).collect();
        names.sort();
        g.check(&format!("export-{id}.files"), &(names.join("\n") + "\n"));
    }
    if let Some(keep) = std::env::var_os("VIBERDB_EXPORT_KEEP") {
        let _ = std::process::Command::new("cp").arg("-r").arg(exp).arg(keep).status();
    }
}

#[cfg(target_os = "linux")]
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// A profile of each schema: the cache, the files of messages, a backup copy and the commands that read it.
#[cfg(target_os = "linux")]
#[test]
fn profile_and_backup_of_each_schema() {
    for schema in [Schema::S69, Schema::S83] {
        let d = tempfile::tempdir().unwrap();
        let prof = profile(d.path(), schema);
        let backup = d.path().join("backup");
        fs::create_dir(&backup).unwrap();
        let backup2 = d.path().join("backup2");
        fs::create_dir(&backup2).unwrap();
        let b2 = backup2.to_str().unwrap().to_string();
        let backup3 = d.path().join("backup3");
        fs::create_dir(&backup3).unwrap();
        let b3 = backup3.to_str().unwrap().to_string();
        let plain_src = d.path().join("source.db").to_str().unwrap().to_string();
        let mut g = Golden::new(&format!("profile-{}", schema.number()), d.path());
        let (p, b) = (prof.to_str().unwrap().to_string(), backup.to_str().unwrap().to_string());
        let out = d.path().join("out");
        let copy_to = out.to_str().unwrap().to_string();
        let exp = d.path().join("export").to_str().unwrap().to_string();
        let exp_copy = d.path().join("export-copy").to_str().unwrap().to_string();
        let cases: Vec<Case<'_>> = vec![
            ("info", ALL, vec!["info"]),
            ("chats", ALL, vec!["chats"]),
            ("messages-files", ALL, vec!["messages", "Alice", "--files"]),
            ("attachments", ALL, vec!["attachments", "Alice"]),
            ("attachments-missing", ALL, vec!["attachments", "Карл", "--missing"]),
            ("attachments-copy", ALL, vec!["attachments", "Alice", "--copy-to", &copy_to]),
            ("decrypt", &["text"], vec!["decrypt"]),
            ("events-end", &["json"], vec!["events"]),
            ("export", ALL, vec!["export", "Alice", "Family", "-o", &exp]),
            ("export-again", &["json"], vec!["export", "Alice", "-o", &exp]),
            ("backup", &["json"], vec!["backup", &b]),
            ("backup-again", &["text", "tsv"], vec!["backup", &b]),
            ("backup-check", ALL, vec!["backup", "--check", &b]),
            ("backup-add", &["json"], vec!["backup", &b2, "--add", &b]),
            ("backup-add-again", &["json"], vec!["backup", &b2, "--add", &b]),
            ("backup-add-profile", &["json"], vec!["backup", &b3, "--add", &p]),
            ("backup-add-plain", &["json"], vec!["--account", "375000000001", "backup", &b3, "--add", &plain_src]),
        ];
        run_cases(&mut g, d.path(), &["--profile", &p], &cases);
        check_export(&mut g, Path::new(&exp));
        let on_copy: Vec<Case<'_>> = vec![
            ("copy-info", ALL, vec!["info"]),
            ("copy-chats", ALL, vec!["chats", "--all"]),
            ("copy-messages", ALL, vec!["messages", "Alice", "--files", "--reactions"]),
            ("copy-search", ALL, vec!["search", "e"]),
            ("copy-attachments", ALL, vec!["attachments", "Alice"]),
            ("copy-sql", ALL, vec!["sql", "select count(*) n from Events"]),
            ("copy-export", &["json"], vec!["export", "Alice", "-o", &exp_copy]),
            ("copy-errors-watch", &["text"], vec!["watch"]),
            ("copy-errors-events", &["text"], vec!["events"]),
            ("copy-errors-decrypt", &["text"], vec!["decrypt"]),
        ];
        run_cases(&mut g, d.path(), &["--profile", "/nonexistent", "--backup", &b], &on_copy);
        g.finish();
    }
}
