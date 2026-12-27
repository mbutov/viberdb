//! `config.toml`, the settings of viberdb (spec 017 FR-004): in the viberdb directory of the user's
//! profile, or the file `VIBERDB_CONFIG` names. viberdb does not create it; a missing file or key means
//! the default. The file is TOML; viberdb reads the part of it its settings need - tables, `key = value`
//! with an integer, a string or a boolean, comments - and leaves other values of keys it does not know
//! alone, so a config of a newer viberdb works with an older one.

use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

/// Days between the background checks for a new release unless the config says otherwise.
pub const DEFAULT_CHECK_DAYS: u32 = 7;

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// the file the settings come from (it may be missing)
    pub path: PathBuf,
    /// `[update] check_days`: 0 turns the check off
    pub check_days: u32,
    /// `[backup] dir`: the copy `backup --follow` keeps without DIR (spec 018 FR-006)
    pub backup_dir: Option<PathBuf>,
    /// `[backup] every`: the least seconds between two updates of the copy
    pub backup_every: Option<u64>,
    /// `[backup] web`: `backup --follow` also serves the web interface of the copy (spec 022 User Story 8)
    pub backup_web: bool,
    /// `[backup] web_port`: its port (default 8423)
    pub backup_web_port: Option<u16>,
    /// `[backup] keep_own_deletions`: `all` (true, the default) keeps what the owner deleted in the copy,
    /// marked; `none` lets it leave (spec 020 FR-002)
    pub keep_own_deletions: bool,
    /// `[backup] forget_own_deletions_in`: chats (ids or names) where the owner's deletions leave the copy
    pub forget_own_deletions_in: Vec<String>,
    /// `[backup] kinds`: the kinds of chats the copy keeps; None (absent) keeps every kind (spec 021 FR-002)
    pub backup_kinds: Option<Vec<String>>,
    /// `[backup] include`: chats (ids or names) the copy keeps whatever their kind
    pub backup_include: Vec<String>,
    /// `[backup] exclude`: chats (ids or names) the copy does not keep, unless `include` names them
    pub backup_exclude: Vec<String>,
}

/// The kinds of chats `[backup] kinds` and `backup --kinds` take (spec 021 FR-001).
pub const CHAT_KINDS: [&str; 3] = ["direct", "group", "community"];

impl Config {
    pub fn defaults(path: PathBuf) -> Config {
        Config {
            path,
            check_days: DEFAULT_CHECK_DAYS,
            backup_dir: None,
            backup_every: None,
            backup_web: false,
            backup_web_port: None,
            keep_own_deletions: true,
            forget_own_deletions_in: Vec::new(),
            backup_kinds: None,
            backup_include: Vec::new(),
            backup_exclude: Vec::new(),
        }
    }
}

/// The path of the config: `VIBERDB_CONFIG`, else `<config base>/viberdb/config.toml`.
pub fn path() -> PathBuf {
    env::var_os("VIBERDB_CONFIG")
        .filter(|v| !v.is_empty())
        .map_or_else(|| crate::base::platform::config_base().join("viberdb").join("config.toml"), PathBuf::from)
}

/// The settings, and a warning when the file is there but cannot be read (the defaults apply then).
pub fn load() -> (Config, Option<String>) {
    let path = path();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => {
            let warning = format!("viberdb: {}: {e}; the defaults apply", path.display());
            return (Config::defaults(path), Some(warning));
        }
    };
    match parse(&text) {
        Ok(c) => (Config { path, ..c }, None),
        Err(e) => {
            let warning = format!("viberdb: {}: {e}; the defaults apply", path.display());
            (Config::defaults(path), Some(warning))
        }
    }
}

/// The text of the config with the table `table` replaced by `entries` (values written as TOML, see
/// `quoted`), or removed when there are none; the other tables, keys and comments stay as they were.
pub fn with_table(text: &str, table: &str, entries: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            let name = t.trim_start_matches('[').split(']').next().unwrap_or("").trim();
            inside = name == table;
        }
        if !inside {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !entries.is_empty() {
        if !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(&format!("[{table}]\n"));
        for (k, v) in entries {
            out.push_str(&format!("{k} = {v}\n"));
        }
    }
    out
}

/// The key of a line `key = value`, None for other lines.
fn key_of(line: &str) -> Option<&str> {
    let t = line.trim();
    if t.starts_with('#') || t.starts_with('[') {
        return None;
    }
    t.split_once('=').map(|(k, _)| k.trim())
}

/// The text of the config with the keys `set` of `table` written (replaced in place, added at the end of the
/// table, the table added when missing) and the keys `remove` taken out; every other key of the table, the other
/// tables and the comments stay. A table left without keys goes.
pub fn with_keys(text: &str, table: &str, set: &[(&str, String)], remove: &[&str]) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let header = lines.iter().position(|l| {
        let t = l.trim();
        t.starts_with('[') && t.trim_start_matches('[').split(']').next().unwrap_or("").trim() == table
    });
    let Some(start) = header else {
        if set.is_empty() {
            return text.to_string();
        }
        return with_table(text, table, set);
    };
    let end = lines[start + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |i| start + 1 + i);
    let mut done = vec![false; set.len()];
    let mut body: Vec<String> = Vec::new();
    for line in &lines[start + 1..end] {
        let key = key_of(line);
        let to_set = key.and_then(|k| set.iter().position(|(sk, _)| *sk == k));
        match (key, to_set) {
            (Some(k), Some(i)) => {
                if !done[i] {
                    body.push(format!("{k} = {}", set[i].1));
                    done[i] = true;
                }
            }
            (Some(k), None) if remove.contains(&k) => {}
            _ => body.push(line.clone()),
        }
    }
    // the new keys after the last key of the table, before its trailing blank lines
    let at = body.iter().rposition(|l| !l.trim().is_empty()).map_or(0, |i| i + 1);
    let added: Vec<String> =
        set.iter().zip(&done).filter(|(_, d)| !**d).map(|((k, v), _)| format!("{k} = {v}")).collect();
    body.splice(at..at, added);
    let keep = body.iter().any(|l| key_of(l).is_some());
    let mut out: Vec<String> = lines.drain(..start).collect();
    if keep {
        out.push(lines[0].clone());
        out.extend(body);
    } else {
        // the table goes with its blank lines; the blank line before it too
        while out.last().is_some_and(|l| l.trim().is_empty()) && end < lines.len() + start {
            out.pop();
        }
    }
    out.extend(lines.drain(end - start..));
    let mut text = out.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    text
}

/// A TOML basic string.
pub fn quoted(v: &str) -> String {
    let mut q = String::from('"');
    for ch in v.chars() {
        match ch {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            '\n' => q.push_str("\\n"),
            '\t' => q.push_str("\\t"),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// Writes the keys `set` of `table` into the config file (created with its directory when missing) and takes the
/// keys `remove` out, leaving the other keys as they are (see `with_keys`).
pub fn set_keys(table: &str, set: &[(&str, String)], remove: &[&str]) -> crate::base::error::Result<PathBuf> {
    use crate::base::error::IoContext;
    let path = path();
    let text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).at(&path),
    };
    if let Err(e) = parse(&text) {
        return crate::base::error::fail(format!("{}: {e}; fix it first", path.display()));
    }
    let new = with_keys(&text, table, set, remove);
    if new == text {
        return Ok(path);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).at(dir)?;
    }
    let tmp = path.with_extension("toml.part");
    fs::write(&tmp, new).at(&tmp)?;
    fs::rename(&tmp, &path).at(&path)?;
    Ok(path)
}

/// A value of the config as far as viberdb reads it.
#[derive(Debug, PartialEq)]
enum Value {
    Int(i64),
    Str(String),
    Bool(bool),
    /// a one-line array of strings and integers (as text)
    List(Vec<String>),
    /// a date, an inline table, another array: fine for a key viberdb does not know
    Other,
}

/// The settings of a config text (the path is left empty).
fn parse(text: &str) -> Result<Config, String> {
    let mut c = Config::defaults(PathBuf::new());
    let mut table = String::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |what: &str| format!("line {}: {what}", n + 1);
        if let Some(name) = line.strip_prefix('[') {
            let name = name.split('#').next().unwrap_or("").trim_end();
            let Some(name) = name.strip_suffix(']') else { return Err(at("a table header without ]")) };
            table = name.trim().trim_matches(['[', ']']).trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { return Err(at("neither a table nor key = value")) };
        let key = key.trim().trim_matches('"');
        if key.is_empty() {
            return Err(at("an empty key"));
        }
        let value = value_of(value.trim()).map_err(|e| at(&e))?;
        match (table.as_str(), key) {
            ("update", "check_days") => {
                c.check_days = match value {
                    Value::Int(d) => u32::try_from(d).map_err(|_| at("check_days must be 0 or more days"))?,
                    _ => return Err(at("check_days must be a number of days")),
                };
            }
            ("backup", "dir") => match value {
                Value::Str(d) if !d.is_empty() => c.backup_dir = Some(PathBuf::from(d)),
                _ => return Err(at("dir must be the path of a directory in quotes")),
            },
            ("backup", "every") => match value {
                Value::Int(n) if n > 0 => c.backup_every = u64::try_from(n).ok(),
                _ => return Err(at("every must be a number of seconds")),
            },
            ("backup", "web") => match value {
                Value::Bool(b) => c.backup_web = b,
                _ => return Err(at("web must be true or false")),
            },
            ("backup", "web_port") => match value {
                Value::Int(n) if (1..=65535).contains(&n) => c.backup_web_port = u16::try_from(n).ok(),
                _ => return Err(at("web_port must be a port number, 1-65535")),
            },
            ("backup", "keep_own_deletions") => match value {
                Value::Str(v) if v == "all" => c.keep_own_deletions = true,
                Value::Str(v) if v == "none" => c.keep_own_deletions = false,
                _ => return Err(at("keep_own_deletions must be \"all\" or \"none\"")),
            },
            ("backup", "forget_own_deletions_in" | "kinds" | "include" | "exclude") => {
                backup_list(&mut c, key, value).map_err(|e| at(&e))?;
            }
            _ => {}
        }
    }
    Ok(c)
}

/// A list of `[backup]`: the chats of `forget_own_deletions_in` (spec 020), and the chat filter (spec 021).
fn backup_list(c: &mut Config, key: &str, value: Value) -> Result<(), String> {
    let Value::List(items) = value else {
        return Err(if key == "kinds" {
            "kinds must be a list of kinds: [\"direct\", \"group\"]".to_string()
        } else {
            format!("{key} must be a list of chats: [\"Name\", 123]")
        });
    };
    match key {
        "kinds" => {
            if let Some(k) = items.iter().find(|k| !CHAT_KINDS.contains(&k.as_str())) {
                return Err(format!("kinds: unknown kind \"{k}\"; the kinds are {}", CHAT_KINDS.join(", ")));
            }
            c.backup_kinds = Some(items);
        }
        "include" => c.backup_include = items,
        "exclude" => c.backup_exclude = items,
        _ => c.forget_own_deletions_in = items,
    }
    Ok(())
}

/// The value after `=`, with a trailing comment dropped.
fn value_of(v: &str) -> Result<Value, String> {
    if let Some(rest) = v.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        while let Some(ch) = chars.next() {
            match ch {
                '"' => {
                    let tail = chars.as_str().trim();
                    if !tail.is_empty() && !tail.starts_with('#') {
                        return Err("text after a string".into());
                    }
                    return Ok(Value::Str(out));
                }
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(c @ ('"' | '\\')) => out.push(c),
                    _ => return Err("an escape viberdb does not read".into()),
                },
                c => out.push(c),
            }
        }
        return Err("a string without its closing quote".into());
    }
    if let Some(list) = v.strip_prefix('[') {
        return Ok(list_of(list).map_or(Value::Other, Value::List));
    }
    let v = v.split('#').next().unwrap_or("").trim();
    Ok(match v {
        "" => return Err("no value".into()),
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => v.replace('_', "").parse::<i64>().map_or(Value::Other, Value::Int),
    })
}

/// The items of a one-line array after its `[`: quoted strings (no escapes but `\"` and `\\`) and integers;
/// None for anything else (a nested array, a table, an unclosed array).
fn list_of(rest: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| c.is_whitespace() || *c == ',') {
            chars.next();
        }
        match chars.next()? {
            ']' => {
                let tail: String = chars.collect();
                let tail = tail.trim();
                return (tail.is_empty() || tail.starts_with('#')).then_some(out);
            }
            '"' => {
                let mut item = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => item.push(chars.next().filter(|c| matches!(c, '"' | '\\'))?),
                        c => item.push(c),
                    }
                }
                out.push(item);
            }
            c if c.is_ascii_digit() || c == '-' => {
                let mut item = c.to_string();
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    item.extend(chars.next());
                }
                out.push(item);
            }
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_and_their_defaults() {
        assert_eq!(parse("").unwrap().check_days, 7, "no file, no key: the default");
        let text = "# viberdb settings\n[update]\n# days\ncheck_days = 3 # every three days\n";
        assert_eq!(parse(text).unwrap().check_days, 3);
        assert_eq!(parse("[update]\ncheck_days = 0").unwrap().check_days, 0, "off");
        assert_eq!(parse("check_days = 1").unwrap().check_days, 7, "outside [update] it is another key");
    }

    #[test]
    fn keys_viberdb_does_not_know_are_left_alone() {
        let text = "[backup]\ndir = \"/backup/viber # not a comment\"\nlist = [1, 2]\nwhen = 2026-12-24\n\
                    [update]\ncheck_days = 14\n[future.table]\nx = { a = 1 }\n";
        assert_eq!(parse(text).unwrap().check_days, 14);
    }

    #[test]
    fn what_the_owner_deleted() {
        let c = parse("").unwrap();
        assert!(c.keep_own_deletions && c.forget_own_deletions_in.is_empty(), "the default keeps everything");
        let c = parse("[backup]\nkeep_own_deletions = \"none\"\nforget_own_deletions_in = [\"Family\", 42, \"a \\\"b\\\"\"] # x\n")
            .unwrap();
        assert!(!c.keep_own_deletions);
        assert_eq!(c.forget_own_deletions_in, ["Family", "42", "a \"b\""]);
        assert_eq!(
            parse("[backup]\nforget_own_deletions_in = []").unwrap().forget_own_deletions_in,
            Vec::<String>::new()
        );
        assert!(parse("[backup]\nkeep_own_deletions = \"some\"").unwrap_err().contains("\"all\" or \"none\""));
        assert!(parse("[backup]\nforget_own_deletions_in = [[1]]").unwrap_err().contains("a list of chats"));
        assert!(parse("[other]\nlist = [[1], {a = 1}]").is_ok(), "an array viberdb does not read elsewhere");
    }

    #[test]
    fn the_chat_filter_of_the_backup() {
        let c = parse("").unwrap();
        assert_eq!((c.backup_kinds, c.backup_include.len(), c.backup_exclude.len()), (None, 0, 0), "every chat");
        let c = parse("[backup]\nkinds = [\"direct\", \"group\"]\ninclude = [\"News\"]\nexclude = [\"Shop\", 12]\n")
            .unwrap();
        assert_eq!(c.backup_kinds, Some(vec!["direct".to_string(), "group".to_string()]));
        assert_eq!((c.backup_include, c.backup_exclude), (vec!["News".to_string()], vec!["Shop".into(), "12".into()]));
        assert_eq!(parse("[backup]\nkinds = []").unwrap().backup_kinds, Some(Vec::new()), "only `include`");
        assert!(parse("[backup]\nkinds = [\"business\"]").unwrap_err().contains("unknown kind \"business\""));
        assert!(parse("[backup]\nkinds = \"direct\"").unwrap_err().contains("a list of kinds"));
        assert!(parse("[backup]\nexclude = 5").unwrap_err().contains("a list of chats"));
    }

    #[test]
    fn errors_name_the_line() {
        for (text, what) in [
            ("[update]\ncheck_days = -1", "line 2: check_days must be 0 or more days"),
            ("[update]\ncheck_days = \"7\"", "line 2: check_days must be a number of days"),
            ("[update\n", "line 1: a table header without ]"),
            ("just words", "line 1: neither a table nor key = value"),
            ("a = \"open", "line 1: a string without its closing quote"),
            ("a =", "line 1: no value"),
        ] {
            assert_eq!(parse(text).unwrap_err(), what, "{text}");
        }
    }

    #[test]
    fn the_backup_table() {
        let c = parse("[backup]\ndir = \"/backup/viber\"\nevery = 120\n").unwrap();
        assert_eq!((c.backup_dir, c.backup_every), (Some(PathBuf::from("/backup/viber")), Some(120)));
        assert_eq!(parse("[backup]\nevery = 0").unwrap_err(), "line 2: every must be a number of seconds");
        let w = parse("[backup]\nweb = true\nweb_port = 8500\n").unwrap();
        assert_eq!((w.backup_web, w.backup_web_port), (true, Some(8500)));
        assert!(!parse("").unwrap().backup_web, "off by default");
        assert_eq!(parse("[backup]\nweb = 1").unwrap_err(), "line 2: web must be true or false");
        assert_eq!(parse("[backup]\nweb_port = 70000").unwrap_err(), "line 2: web_port must be a port number, 1-65535");
        assert_eq!(parse("[backup]\ndir = 1").unwrap_err(), "line 2: dir must be the path of a directory in quotes");
    }

    #[test]
    fn a_table_is_written_and_removed_with_the_rest_kept() {
        let text = "# mine\n[update]\ncheck_days = 3\n\n[backup]\ndir = \"/old\"\n# about backup\n[other]\nx = 1\n";
        let dir = r#"C:\Users\me "copy""#;
        let new = with_table(text, "backup", &[("dir", quoted(dir)), ("every", "60".to_string())]);
        assert_eq!(
            new,
            "# mine\n[update]\ncheck_days = 3\n\n[other]\nx = 1\n\n[backup]\ndir = \"C:\\\\Users\\\\me \\\"copy\\\"\"\nevery = 60\n"
        );
        let c = parse(&new).unwrap();
        assert_eq!(
            (c.check_days, c.backup_dir.as_deref(), c.backup_every),
            (3, Some(std::path::Path::new(dir)), Some(60))
        );
        assert_eq!(with_table(&new, "backup", &[]), "# mine\n[update]\ncheck_days = 3\n\n[other]\nx = 1\n\n");
        assert_eq!(with_table("", "backup", &[("dir", quoted("/b"))]), "[backup]\ndir = \"/b\"\n");
    }

    #[test]
    fn keys_of_a_table_change_and_the_others_stay() {
        let text = "# mine\n[backup]\nkinds = [\"direct\"]\ndir = \"/old\"\n\n[update]\ncheck_days = 3\n";
        let new = with_keys(text, "backup", &[("dir", quoted("/b")), ("web", "true".into())], &["every"]);
        assert_eq!(
            new,
            "# mine\n[backup]\nkinds = [\"direct\"]\ndir = \"/b\"\nweb = true\n\n[update]\ncheck_days = 3\n"
        );
        assert!(parse(&new).is_ok());
        // the service gone: its keys go, the chat filter stays
        let gone = with_keys(&new, "backup", &[], &["dir", "every", "web", "web_port"]);
        assert_eq!(gone, "# mine\n[backup]\nkinds = [\"direct\"]\n\n[update]\ncheck_days = 3\n");
        // a table left without keys goes
        let only = with_keys("[backup]\ndir = \"/b\"\n\n[update]\ncheck_days = 3\n", "backup", &[], &["dir"]);
        assert_eq!(only, "[update]\ncheck_days = 3\n");
        assert_eq!(with_keys("", "backup", &[("dir", quoted("/b"))], &[]), "[backup]\ndir = \"/b\"\n");
        assert_eq!(with_keys("[update]\ncheck_days = 3\n", "backup", &[], &["dir"]), "[update]\ncheck_days = 3\n");
    }

    #[test]
    fn values() {
        assert_eq!(value_of("\"a \\\"b\\\"\" # c"), Ok(Value::Str("a \"b\"".into())));
        assert_eq!(value_of("1_000"), Ok(Value::Int(1000)));
        assert_eq!(value_of("true"), Ok(Value::Bool(true)));
        assert_eq!(value_of("3.5"), Ok(Value::Other));
    }
}
