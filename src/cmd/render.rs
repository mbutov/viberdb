//! The text of the records many commands share: a message, an event.

use crate::base::json::{plain, truthy};
use crate::history::{Message, field};

/// The first n characters (not bytes).
pub fn chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn message(m: &Message, with_chat: bool, path: Option<&str>) -> String {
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
pub fn event(r: &Message) -> String {
    match field(r, "event") {
        "deleted" => format!(
            "{} [{}] a message was deleted (for {})",
            field(r, "time"),
            field(r, "chat"),
            field(r, "deleted_for")
        ),
        "edited" => format!("{} (edited)", message(r, true, None)),
        _ => message(r, true, None),
    }
}
