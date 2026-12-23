//! What `search` looks for and where it matched (spec 005 FR-022, research R3): the text of a message, then
//! the fields of its JSON metadata a person would search for, then (with --meta) the whole metadata.

use serde_json::Value;

use super::fold::fold;

/// How a text is compared with the query.
#[derive(Clone, Debug)]
enum Pattern {
    /// a part of the text, folded
    Substring(String),
}

impl Pattern {
    fn hit(&self, text: &str) -> bool {
        match self {
            Pattern::Substring(needle) => fold(text).contains(needle.as_str()),
        }
    }
}

/// The pattern of a search and whether the whole metadata counts.
#[derive(Clone, Debug)]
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
    pub fn substring(text: &str, meta: bool) -> Matcher {
        Matcher { pattern: Pattern::Substring(fold(text)), meta }
    }

    /// Where a message with this body and metadata (JSON text) matched: `text`, `file_name`, `link`,
    /// `contact`, `pin`, `invite`, `meta` - the first of them; None when it did not.
    pub fn field(&self, body: &str, info: &str) -> Option<&'static str> {
        if !body.is_empty() && self.pattern.hit(body) {
            return Some("text");
        }
        if info.is_empty() {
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
