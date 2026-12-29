//! Values as people read them: JSON values as text, whether a value counts as given, names without the
//! marks Viber wraps them in.

use serde_json::{Map, Value};

/// One JSON line, non-ASCII kept as is.
pub fn json_line(v: &Value) -> String {
    v.to_string()
}

/// Indented JSON for a single object (`info --format json`).
pub fn json_pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

/// A value as text: strings as they are, null empty, lists joined with ", ", objects as JSON.
pub fn plain(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(plain).collect::<Vec<_>>().join(", "),
        other => other.to_string(),
    }
}

/// A string field of a JSON object ("" when absent or not a string).
pub fn field<'a>(m: &'a Map<String, Value>, k: &str) -> &'a str {
    m.get(k).and_then(Value::as_str).unwrap_or("")
}

/// Whether a value counts as given: null, false, 0, "" and empty containers do not.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

/// Viber wraps names in bidi isolation marks; drop them and surrounding spaces. A line break or another control
/// character in a name is a space.
pub fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}'))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// A text for a terminal: other people wrote it, so the characters that move the cursor, change colours or turn the
/// direction of the text are shown as U+FFFD; line breaks and tabs stay.
pub fn printable(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' | '\t' => c,
            '\u{202a}'..='\u{202e}' => '\u{fffd}',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn plain_text() {
        assert_eq!(plain(&json!(true)), "true");
        assert_eq!(plain(&json!(null)), "");
        assert_eq!(plain(&json!(["a", 1])), "a, 1");
    }

    #[test]
    fn clean_drops_bidi_marks() {
        assert_eq!(clean(" \u{2068}Alice\u{2069}\u{200e} "), "Alice");
        assert_eq!(clean("Alice\nSmith\n"), "Alice Smith");
    }

    #[test]
    fn a_text_cannot_drive_the_terminal() {
        assert_eq!(
            printable("a\u{1b}[31mb\rc\u{0}\u{202e}d\n\te\u{9b}"),
            "a\u{fffd}[31mb\u{fffd}c\u{fffd}\u{fffd}d\n\te\u{fffd}"
        );
    }
}
