//! The text of the records many commands share: a message, an event.

use crate::base::json::{plain, truthy};
use crate::history::{Body, Event, Message};

/// The first n characters (not bytes).
pub fn chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn message(m: &Message, with_chat: bool, path: Option<&str>) -> String {
    let mut head = format!("{} ", m.time);
    if with_chat {
        head += &format!("[{}] ", m.chat);
    }
    head += &m.sender;
    let mut body = plain(&m.text);
    if m.kind != "text" {
        let mut label = m.kind.clone();
        if truthy(&m.file_name) {
            label += &format!(": {}", plain(&m.file_name));
        }
        body = format!("[{label}] {body}").trim_end().to_string();
    }
    if let Some(p) = path.filter(|p| !p.is_empty()) {
        body += &format!("  <{p}>");
    }
    if truthy(&m.reply_text) {
        body = format!("(reply to: {}) {body}", chars(&plain(&m.reply_text), 60));
    }
    format!("{head}: {}", body.replace('\n', "\n    "))
}

/// An event record of watch/events as text.
pub fn event(e: &Event) -> String {
    match &e.body {
        Body::Deleted(d) => format!("{} [{}] a message was deleted (for {})", d.time, d.chat, d.deleted_for),
        Body::Message(m) if e.event == "edited" => format!("{} (edited)", message(m, true, None)),
        Body::Message(m) => message(m, true, None),
    }
}
