//! What `search` looks for and where it matched (spec 005 FR-022, research R3): the text of a message, then
//! the fields of its JSON metadata a person would search for, then (with --meta) the whole metadata.

use std::sync::Arc;

use regex::{Regex, RegexBuilder};
use serde_json::Value;

use super::fold::{fold, fold_into, fold_yo};
use super::stem::{Stems, consecutive, is_word_char, stem_prefix, typos, within, words};
use crate::base::error::{Result, fail};

/// How the text of a search is read (`search --word`, `--regex`, `--forms`, `--fuzzy`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// a part of the text
    #[default]
    Substring,
    /// whole words only
    Words,
    /// a regular expression; with `words` it must match whole words
    Regex { words: bool },
    /// the forms of the words (stemming)
    Forms,
    /// the words with typos (Levenshtein)
    Fuzzy,
}

/// How a text is compared with the query.
#[derive(Clone)]
enum Pattern {
    /// a part of the text, folded
    Substring(String),
    /// the folded query, as whole words
    Words(String),
    /// on the text with "ё" folded, case-insensitive
    Regex(Regex),
    /// the stems of the words of the query, in order
    Forms(Arc<Stems>, Vec<String>),
    /// the folded words of the query with the typos each may have, in order
    Fuzzy(Vec<(String, usize)>),
}

std::thread_local! {
    /// The folded text being compared: one buffer for all the texts of a search.
    static FOLDED: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// `f` on the folded `text`.
fn folded<R>(text: &str, f: impl FnOnce(&str) -> R) -> R {
    FOLDED.with(|b| {
        let mut b = b.borrow_mut();
        fold_into(text, &mut b);
        f(&b)
    })
}

impl Pattern {
    fn hit(&self, text: &str) -> bool {
        match self {
            Pattern::Substring(needle) => folded(text, |t| t.contains(needle.as_str())),
            Pattern::Words(needle) => folded(text, |t| whole_words(t, needle)),
            Pattern::Regex(re) => re.is_match(&fold_yo(text)),
            Pattern::Forms(stems, want) => folded(text, |t| {
                // a stem is a beginning of its words (stem_prefix): a word that does not begin so is not stemmed
                want.iter().all(|s| t.contains(stem_prefix(s)))
                    && consecutive(t, want, |stem, w| w.starts_with(stem_prefix(stem)) && stems.stem(w) == *stem)
            }),
            Pattern::Fuzzy(want) => folded(text, |t| consecutive(t, want, |(q, k), w| within(q, w, *k))),
        }
    }

    /// Whether a field of the JSON metadata `info` can match at all: a field is a part of the text, so the
    /// folded metadata must hold the query (or every stem of it). Escapes (`\\`) may hide it: then yes.
    fn may_hit_in(&self, info: &str) -> bool {
        if info.contains('\\') {
            return true;
        }
        match self {
            Pattern::Substring(needle) | Pattern::Words(needle) => folded(info, |t| t.contains(needle.as_str())),
            Pattern::Forms(_, want) => folded(info, |t| want.iter().all(|s| t.contains(stem_prefix(s)))),
            Pattern::Regex(_) | Pattern::Fuzzy(_) => true,
        }
    }
}

/// Whether `needle` stands in `text` as whole words: no letter, digit or `_` right before or after it (an
/// edge of the needle that is not a word character needs no boundary).
fn whole_words(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let starts = needle.chars().next().is_some_and(is_word_char);
    let ends = needle.chars().next_back().is_some_and(is_word_char);
    text.match_indices(needle).any(|(i, _)| {
        let before = text[..i].chars().next_back().is_some_and(is_word_char);
        let after = text[i + needle.len()..].chars().next().is_some_and(is_word_char);
        !(starts && before) && !(ends && after)
    })
}

/// A regular expression of `--regex`: case-insensitive, "ё" as "е"; an error shows its place; one that
/// matches an empty text would find everything and is refused.
fn regex(text: &str, words: bool) -> Result<Regex> {
    let text = fold_yo(text);
    let pattern = if words { format!(r"\b(?:{text})\b") } else { text.clone() };
    let re = match RegexBuilder::new(&pattern).case_insensitive(true).build() {
        Ok(re) => re,
        // the error of the expression as given, not of the one with the word boundaries around it
        Err(e) => return fail(format!("--regex: {}", RegexBuilder::new(&text).build().err().unwrap_or(e))),
    };
    if re.is_match("") {
        return fail("--regex: the expression matches an empty text (it would find everything)");
    }
    Ok(re)
}

/// The pattern of a search and whether the whole metadata counts.
#[derive(Clone)]
pub struct Matcher {
    pattern: Pattern,
    meta: bool,
}

/// The fields of Info (the JSON metadata of a message) by the name of `match` they give, in the order of
/// FR-022 after `text`: file names, link previews, shared contacts, pins, invitations. The quoted text of a
/// reply is left out: it belongs to the other message, which is found by itself.
const INFO_FIELDS: [(&str, &[&[&str]]); 5] = [
    ("file_name", &[&["fileInfo", "FileName"]]),
    ("link", &[&["Text"], &["Title"], &["URL"]]),
    ("contact", &[&["Name"], &["PhoneNumber"]]),
    ("pin", &[&["pin", "text"]]),
    (
        "invite",
        &[
            &["groupReferralInfo", "groupName"],
            &["inviteCommunityInfo", "communityName"],
            &["inviteCommunityInfo", "communityDescription"],
            &["chatReferralInfo", "name"],
        ],
    ),
];

impl Matcher {
    /// A part of the text, case and "ё" folded (FR-001).
    #[cfg(test)]
    pub fn substring(text: &str, meta: bool) -> Matcher {
        Matcher { pattern: Pattern::Substring(fold(text)), meta }
    }

    /// The text of a search read as `mode`; a bad regular expression fails.
    pub fn new(text: &str, mode: Mode, meta: bool) -> Result<Matcher> {
        // only marks a comparison leaves out, or (for --forms and --fuzzy) no word: it would match every text
        let nothing = match mode {
            Mode::Substring | Mode::Words => fold(text).is_empty(),
            Mode::Forms | Mode::Fuzzy => words(&fold(text)).next().is_none(),
            Mode::Regex { .. } => false,
        };
        if nothing {
            return fail("TEXT has nothing to search for");
        }
        let pattern = match mode {
            Mode::Substring => Pattern::Substring(fold(text)),
            Mode::Words => Pattern::Words(fold(text)),
            Mode::Regex { words } => Pattern::Regex(regex(text, words)?),
            Mode::Forms => {
                let stems = Stems::new();
                let want = words(&fold(text)).map(|w| stems.stem(w)).collect();
                Pattern::Forms(Arc::new(stems), want)
            }
            Mode::Fuzzy => Pattern::Fuzzy(words(&fold(text)).map(|w| (w.to_string(), typos(w))).collect()),
        };
        Ok(Matcher { pattern, meta })
    }

    /// Where a message with this body and metadata (JSON text) matched: `text`, `file_name`, `link`,
    /// `contact`, `pin`, `invite`, `meta` - the first of them; None when it did not.
    pub fn field(&self, body: &str, info: &str) -> Option<&'static str> {
        if !body.is_empty() && self.pattern.hit(body) {
            return Some("text");
        }
        if info.is_empty() || !self.pattern.may_hit_in(info) {
            return None;
        }
        if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(info) {
            for (name, paths) in INFO_FIELDS {
                let hit = paths.iter().any(|path| {
                    let mut v = m.get(path[0]);
                    for key in &path[1..] {
                        v = v.and_then(|x| x.get(*key));
                    }
                    v.and_then(Value::as_str).is_some_and(|s| self.pattern.hit(s))
                });
                if hit {
                    return Some(name);
                }
            }
        }
        (self.meta && self.pattern.hit(info)).then_some("meta")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(texts: &[&str], query: &str, mode: Mode) -> Vec<String> {
        let m = Matcher::new(query, mode, false).unwrap();
        texts.iter().filter(|t| m.field(t, "").is_some()).map(std::string::ToString::to_string).collect()
    }

    /// User Story 3: whole words and regular expressions.
    #[test]
    fn words_and_regular_expressions() {
        let texts = ["кот", "Кот пришёл", "который час", "котик", "Договор N 12-345", "договор nr.12/345"];
        assert_eq!(found(&texts, "кот", Mode::Words), ["кот", "Кот пришёл"]);
        assert_eq!(found(&texts, "кот пришел", Mode::Words), ["Кот пришёл"]);
        let contracts = found(&texts, r"договор\W*(nr?)?\W*\d+[-/]\d+", Mode::Regex { words: false });
        assert_eq!(contracts, ["Договор N 12-345", "договор nr.12/345"]);
        assert_eq!(found(&texts, "кот", Mode::Regex { words: true }), ["кот", "Кот пришёл"]);
        assert_eq!(found(&texts, "ПРИШЁЛ", Mode::Regex { words: false }), ["Кот пришёл"]);
        assert_eq!(found(&["a.b", "axb"], "a.b", Mode::Words), ["a.b"], "not a pattern");
        assert_eq!(found(&["(x)", "x"], "(x)", Mode::Words), ["(x)"]);
    }

    #[test]
    fn bad_and_empty_regular_expressions_fail() {
        let err = |q: &str| Matcher::new(q, Mode::Regex { words: false }, false).err().map(|e| e.to_string());
        let bad = err("договор(").unwrap();
        assert!(bad.starts_with("--regex: ") && bad.contains('^') && bad.contains("unclosed group"), "{bad}");
        assert!(err("a*").unwrap().contains("empty text"));
        assert!(err("(a|)").is_some() && err(r"\d+").is_none());
        assert!(Matcher::new("x(", Mode::Regex { words: true }, false).err().unwrap().to_string().contains("x("));
    }

    /// User Story 6 and FR-018: word forms and typos.
    #[test]
    fn forms_and_typos() {
        let texts = ["выставил счёт", "по счету", "два счета", "счастье", "Invoices sent", "в 2025 году"];
        assert_eq!(found(&texts, "счёт", Mode::Forms), ["выставил счёт", "по счету", "два счета"]);
        assert_eq!(found(&texts, "invoice", Mode::Forms), ["Invoices sent"]);
        assert_eq!(found(&texts, "2025", Mode::Forms), ["в 2025 году"]);
        assert_eq!(found(&texts, "202", Mode::Forms), Vec::<String>::new(), "a number is a whole word");
        assert_eq!(found(&texts, "выставлю счета", Mode::Forms), Vec::<String>::new());
        let typos = ["продаю гараж", "продаю гаражь", "гарж", "кит", "квартира", "кваритра"];
        assert_eq!(found(&typos, "гараж", Mode::Fuzzy), ["продаю гараж", "продаю гаражь", "гарж"]);
        assert_eq!(found(&typos, "кот", Mode::Fuzzy), Vec::<String>::new(), "short words exactly");
        assert_eq!(found(&typos, "квартира", Mode::Fuzzy), ["квартира", "кваритра"]);
        assert_eq!(found(&typos, "продаю гараж", Mode::Fuzzy), ["продаю гараж", "продаю гаражь"]);
    }

    #[test]
    fn fields_in_their_order() {
        let m = Matcher::substring("Отчёт", false);
        assert_eq!(m.field("новый отчет", r#"{"fileInfo": {"FileName": "otchet.pdf"}}"#), Some("text"));
        assert_eq!(m.field("", r#"{"fileInfo": {"FileName": "ОТЧЁТ.pdf"}}"#), Some("file_name"));
        assert_eq!(m.field("", r#"{"Title": "отчет", "Name": "отчет"}"#), Some("link"));
        assert_eq!(m.field("", r#"{"Name": "Отчет Иванов"}"#), Some("contact"));
        assert_eq!(m.field("", r#"{"pin": {"text": "отчет"}}"#), Some("pin"));
        assert_eq!(m.field("", r#"{"inviteCommunityInfo": {"communityDescription": "отчеты"}}"#), Some("invite"));
        assert_eq!(m.field("", r#"{"quote": {"text": "отчет"}}"#), None, "not the quote of a reply");
        let meta = Matcher::substring("fileinfo", true);
        assert_eq!(meta.field("", r#"{"fileInfo": {}}"#), Some("meta"));
        assert_eq!(meta.field("", "not json"), None);
    }
}
