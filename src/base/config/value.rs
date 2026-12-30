//! The part of TOML the settings of viberdb need: `key = value` with an integer, a string in double or single
//! quotes, a boolean, or an array of strings and integers over one line or several.

use std::iter::Peekable;
use std::str::Chars;

/// A value of the config as far as viberdb reads it.
#[derive(Debug, PartialEq)]
pub(super) enum Value {
    Int(i64),
    Str(String),
    Bool(bool),
    /// an array of strings and integers (as text)
    List(Vec<String>),
    /// a date, an inline table, another array: fine for a key viberdb does not know
    Other,
}

/// The lines of a config that say something, trimmed, with the numbers of their first lines; an array over
/// several lines is one of them, without its comments.
pub(super) fn statements(text: &str) -> Result<Vec<(usize, String)>, String> {
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((n, raw)) = lines.next() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let array =
            !line.starts_with('[') && line.split_once('=').is_some_and(|(_, v)| v.trim_start().starts_with('['));
        if !array {
            out.push((n + 1, line.to_string()));
            continue;
        }
        let (mut whole, mut depth) = without_comment(line);
        while depth > 0 {
            let Some((_, next)) = lines.next() else {
                return Err(format!("line {}: an array without its closing ]", n + 1));
            };
            let (part, more) = without_comment(next);
            whole.push(' ');
            whole.push_str(part.trim());
            depth += more;
        }
        out.push((n + 1, whole.trim().to_string()));
    }
    Ok(out)
}

/// The line without its comment, and how many more brackets it opens than it closes (outside of strings).
fn without_comment(line: &str) -> (String, i32) {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for (i, ch) in line.char_indices() {
        match (quote, ch) {
            _ if escaped => escaped = false,
            (Some('"'), '\\') => escaped = true,
            (Some(q), c) if q == c => quote = None,
            (None, '"' | '\'') => quote = Some(ch),
            (None, '[') => depth += 1,
            (None, ']') => depth -= 1,
            (None, '#') => return (line[..i].to_string(), depth),
            _ => {}
        }
    }
    (line.to_string(), depth)
}

/// The rest of a string after its opening `quote`: single quotes take everything as it is.
fn string_of(chars: &mut Peekable<Chars<'_>>, quote: char) -> Result<String, String> {
    let mut out = String::new();
    while let Some(ch) = chars.next() {
        match ch {
            c if c == quote => return Ok(out),
            '\\' if quote == '"' => out.push(escape_of(chars).ok_or("an escape viberdb does not read")?),
            c => out.push(c),
        }
    }
    Err("a string without its closing quote".into())
}

/// The character an escape stands for, after its backslash.
fn escape_of(chars: &mut Peekable<Chars<'_>>) -> Option<char> {
    let digits = match chars.next()? {
        'n' => return Some('\n'),
        't' => return Some('\t'),
        'r' => return Some('\r'),
        c @ ('"' | '\\') => return Some(c),
        'u' => 4,
        'U' => 8,
        _ => return None,
    };
    let hex: String = chars.by_ref().take(digits).collect();
    (hex.chars().count() == digits).then(|| u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32))?
}

/// The value after `=`, with a trailing comment dropped.
pub(super) fn value_of(v: &str) -> Result<Value, String> {
    let mut chars = v.chars().peekable();
    if let Some(quote) = chars.next_if(|c| matches!(c, '"' | '\'')) {
        let s = string_of(&mut chars, quote)?;
        let tail: String = chars.collect();
        let tail = tail.trim();
        if !tail.is_empty() && !tail.starts_with('#') {
            return Err("text after a string".into());
        }
        return Ok(Value::Str(s));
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

/// The items of an array after its `[`: strings and integers; None for anything else (a nested array, a table).
fn list_of(rest: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut chars = rest.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace() || *c == ',').is_some() {}
        match chars.next()? {
            ']' => {
                let tail: String = chars.collect();
                let tail = tail.trim();
                return (tail.is_empty() || tail.starts_with('#')).then_some(out);
            }
            quote @ ('"' | '\'') => out.push(string_of(&mut chars, quote).ok()?),
            c if c.is_ascii_digit() || c == '-' => {
                let mut item = c.to_string();
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    item.push(d);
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
    fn values() {
        assert_eq!(value_of("\"a \\\"b\\\"\" # c"), Ok(Value::Str("a \"b\"".into())));
        assert_eq!(value_of("1_000"), Ok(Value::Int(1000)));
        assert_eq!(value_of("true"), Ok(Value::Bool(true)));
        assert_eq!(value_of("3.5"), Ok(Value::Other));
        assert_eq!(value_of(r"'C:\new # it' # c"), Ok(Value::Str(r"C:\new # it".into())), "single quotes: as it is");
        assert_eq!(value_of(r#""\u0416\U0001F600\r""#), Ok(Value::Str("\u{416}\u{1F600}\r".into())));
        assert!(value_of(r#""\u04""#).is_err() && value_of(r#""\x""#).is_err());
        assert_eq!(
            value_of(r#"['a "b"', "c]", -5,]"#),
            Ok(Value::List(vec!["a \"b\"".into(), "c]".into(), "-5".into()]))
        );
    }

    #[test]
    fn an_array_over_several_lines_is_one_statement() {
        let text = "a = 1\nlist = [ # chats\n  \"one ] #1\", # the first\n\n  'two [',\n] # end\nb = 2\n[t]\n";
        let got = statements(text).unwrap();
        assert_eq!(got.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 2, 7, 8]);
        let (_, list) = got[1].1.split_once('=').unwrap();
        assert_eq!(value_of(list.trim()), Ok(Value::List(vec!["one ] #1".into(), "two [".into()])));
        assert_eq!(statements("x = [\n\"a\"\n").unwrap_err(), "line 1: an array without its closing ]");
    }
}
