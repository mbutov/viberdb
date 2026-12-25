//! Text as it is compared (spec 005 FR-001): case beyond ASCII folded, "ё" as "е", without the isolation
//! marks Viber wraps names in. A query is folded the same way as what it is compared with.

/// Lowercase, "ё" -> "е", without the bidi marks U+2066-U+2069, U+200E, U+200F.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    fold_into(s, &mut out);
    out
}

/// `fold` into `out` (cleared first): a search folds every text it looks at, into one buffer.
pub fn fold_into(s: &str, out: &mut String) {
    out.clear();
    if s.is_ascii() {
        out.push_str(s);
        out.make_ascii_lowercase();
        return;
    }
    for c in s.chars() {
        match c {
            '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' => {}
            'ё' | 'Ё' => out.push('е'),
            c if c.is_ascii() => out.push(c.to_ascii_lowercase()),
            c => out.extend(c.to_lowercase()),
        }
    }
}

/// Only "ё" -> "е" and "Ё" -> "Е": the text of a regular expression, which folds case itself.
pub fn fold_yo(s: &str) -> String {
    if !s.contains(['ё', 'Ё']) {
        return s.to_string();
    }
    s.replace('ё', "е").replace('Ё', "Е")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_yo_and_marks() {
        assert_eq!(fold("\u{2068}Пётр\u{2069}"), "петр");
        assert_eq!(fold("ЁЛКА Tree"), "елка tree");
        assert_eq!(fold_yo("Ёж ёлка"), "Еж елка");
    }
}
