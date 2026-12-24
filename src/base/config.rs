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
            return (Config { path, check_days: DEFAULT_CHECK_DAYS }, Some(warning));
        }
    };
    match parse(&text) {
        Ok(c) => (Config { path, ..c }, None),
        Err(e) => {
            let warning = format!("viberdb: {}: {e}; the defaults apply", path.display());
            (Config { path, check_days: DEFAULT_CHECK_DAYS }, Some(warning))
        }
    }
}

/// A value of the config as far as viberdb reads it.
#[derive(Debug, PartialEq)]
enum Value {
    Int(i64),
    Str(String),
    Bool(bool),
    /// an array, a date, an inline table: fine for a key viberdb does not know
    Other,
}

/// The settings of a config text (the path is left empty).
fn parse(text: &str) -> Result<Config, String> {
    let mut c = Config { path: PathBuf::new(), check_days: DEFAULT_CHECK_DAYS };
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
        if (table.as_str(), key) == ("update", "check_days") {
            c.check_days = match value {
                Value::Int(d) => u32::try_from(d).map_err(|_| at("check_days must be 0 or more days"))?,
                _ => return Err(at("check_days must be a number of days")),
            };
        }
    }
    Ok(c)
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
    let v = v.split('#').next().unwrap_or("").trim();
    Ok(match v {
        "" => return Err("no value".into()),
        "true" => Value::Bool(true),
        "false" => Value::Bool(false),
        _ => v.replace('_', "").parse::<i64>().map_or(Value::Other, Value::Int),
    })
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
    fn values() {
        assert_eq!(value_of("\"a \\\"b\\\"\" # c"), Ok(Value::Str("a \"b\"".into())));
        assert_eq!(value_of("1_000"), Ok(Value::Int(1000)));
        assert_eq!(value_of("true"), Ok(Value::Bool(true)));
        assert_eq!(value_of("3.5"), Ok(Value::Other));
    }
}
