//! The pages of the export (spec 003 FR-002, FR-019, contracts/export-dir.md): the table of contents, the
//! page of a chat, the pages of its months. Every text from the conversation goes through `html::esc`.

use std::collections::HashMap;

use super::dir::Listed;
use super::html::{esc, page, text};
use crate::base::json::{plain, truthy};
use crate::history::Message;

/// A message of the export with its attachment.
pub struct Item {
    pub m: Message,
    /// `file`, `thumbnail`, `missing`, `no_profile`; None without an attachment
    pub status: Option<&'static str>,
    /// the copy relative to the export directory
    pub file_path: Option<String>,
}

/// The chat a page shows.
pub struct ChatView<'a> {
    pub name: &'a str,
    pub kind: &'a str,
    /// the chat picture relative to the export directory, "" without one
    pub avatar: &'a str,
}

/// Who reacted to a message, by the key of the message.
pub type Reactions = HashMap<String, Vec<String>>;

/// The month of a local time `YYYY-MM-DD ...`.
pub fn month_of(time: &str) -> &str {
    time.get(0..7).unwrap_or("0000-00")
}

/// A picture or the initials of a name.
fn avatar(src: &str, name: &str, up: &str) -> String {
    if src.is_empty() {
        let initial: String =
            name.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().collect()).unwrap_or_default();
        format!("<span class=\"ava\">{}</span>", esc(&initial))
    } else {
        format!("<img class=\"ava\" src=\"{up}{}\" alt=\"\">", esc(src))
    }
}

/// The table of contents (`DIR/index.html`).
pub fn index_page(chats: &[Listed]) -> String {
    let mut body = String::from("<h1>Viber</h1>\n<ul class=\"chats\">\n");
    for c in chats {
        body += &format!(
            "<li>{}<div><a href=\"{}/index.html\">{}</a><div class=\"muted\">{} &middot; {} &middot; {} &ndash; {}</div></div></li>\n",
            avatar(&c.avatar, &c.name, ""),
            c.id,
            esc(&c.name),
            esc(&c.kind),
            c.messages,
            esc(&c.first),
            esc(&c.last)
        );
    }
    body += "</ul>\n";
    page("Viber", "style.css", &body)
}

/// The page of a chat (`DIR/<id>/index.html`): picture, members, details, months.
pub fn chat_page(
    chat: &ChatView<'_>,
    members: &[(String, String)],
    months: &[(String, usize)],
    details: &[(&str, String)],
) -> String {
    let mut body = format!(
        "<nav><a href=\"../index.html\">&larr; all chats</a></nav>\n<h1>{} {}</h1>\n",
        avatar(chat.avatar, chat.name, "../"),
        esc(chat.name)
    );
    body += "<table class=\"details\">\n";
    for (k, v) in details {
        body += &format!("<tr><td class=\"muted\">{}</td><td>{}</td></tr>\n", esc(k), esc(v));
    }
    body += "</table>\n";
    if !members.is_empty() {
        body += "<p class=\"muted\">members</p>\n<ul class=\"chats\">\n";
        for (name, face) in members {
            body += &format!("<li>{}<span>{}</span></li>\n", avatar(face, name, "../"), esc(name));
        }
        body += "</ul>\n";
    }
    body += "<ul class=\"months\">\n";
    for (month, n) in months {
        body += &format!("<li><a href=\"{month}.html\">{month}</a><span class=\"muted\">{n}</span></li>\n");
    }
    body += "</ul>\n";
    page(chat.name, "../style.css", &body)
}

/// Where each message is: its month by key, for the links of replies across months.
pub type Months = HashMap<String, String>;

/// The page of a month (`DIR/<id>/YYYY-MM.html`).
pub fn month_page(
    chat: &ChatView<'_>,
    month: &str,
    nav: (Option<&str>, Option<&str>),
    items: &[&Item],
    ctx: (&Reactions, &Months),
) -> String {
    let mut body = String::from("<nav><a href=\"index.html\">&larr; chat</a>");
    if let Some(p) = nav.0 {
        body += &format!("<a href=\"{p}.html\">&larr; {p}</a>");
    }
    if let Some(n) = nav.1 {
        body += &format!("<a href=\"{n}.html\">{n} &rarr;</a>");
    }
    body += &format!("</nav>\n<h1>{} &middot; {month}</h1>\n", esc(chat.name));
    let mut day = "";
    for it in items {
        let d = it.m.time.get(0..10).unwrap_or("");
        if d != day {
            body += &format!("<div class=\"day\">{d}</div>\n");
            day = d;
        }
        body += &message(it, chat.kind != "direct", ctx);
    }
    page(&format!("{} {month}", chat.name), "../style.css", &body)
}

/// Kinds shown as one line, not as a message.
fn is_event(kind: &str) -> bool {
    matches!(kind, "call" | "pin" | "service" | "deleted")
}

/// One message (or event line) of a month page.
fn message(it: &Item, group: bool, (reactions, months): (&Reactions, &Months)) -> String {
    let m = &it.m;
    let key = m.key();
    if is_event(&m.kind) {
        let what = if m.kind == "deleted" { "message deleted".to_string() } else { m.kind.clone() };
        let t = if truthy(&m.text) { format!(": {}", text(&plain(&m.text))) } else { String::new() };
        return format!(
            "<div class=\"e\" id=\"m{}\">{} &middot; {}{t} &middot; {}</div>\n",
            esc(&key),
            esc(&m.sender),
            esc(&what),
            esc(&m.time)
        );
    }
    let mut s =
        format!("<div class=\"m {}\" id=\"m{}\">\n<div class=\"h\">", if m.outgoing { "out" } else { "in" }, esc(&key));
    if group || !m.outgoing {
        s += &format!("<span class=\"a\">{}</span> ", esc(&m.sender));
    }
    s += &esc(m.time.get(11..16).unwrap_or(&m.time));
    s += &marks(m);
    s += "</div>\n";
    s += &reply(m, months);
    let file = attachment(it);
    if file.is_empty() && !truthy(&m.text) && m.kind != "sticker" {
        s += &format!("<div class=\"muted\">{}</div>\n", esc(&m.kind));
    }
    s += &file;
    // the text of a sticker is its number (the record has it as `sticker_id`)
    let t = if truthy(&m.text) && m.kind != "sticker" { plain(&m.text) } else { String::new() };
    if !t.is_empty() {
        s += &format!("<div class=\"x\">{}</div>\n", text(&t));
    }
    if let Some(who) = reactions.get(&key) {
        let names = if group { format!(": {}", esc(&who.join(", "))) } else { String::new() };
        s += &format!("<div class=\"r\">&#10084; {}{names}</div>\n", who.len());
    }
    s + "</div>\n"
}

fn marks(m: &Message) -> String {
    let mut s = String::new();
    let mut mark = |class: &str, t: &str| s += &format!("<span class=\"mark{class}\">{}</span>", esc(t));
    if m.edited {
        mark("", "edited");
    }
    if m.forwarded == Some(true) {
        mark("", "forwarded");
    }
    if m.kind == "sticker" {
        mark("", "sticker");
    }
    if let Some(d) = &m.deleted {
        mark(" del", &format!("deleted in Viber {}", d.noticed));
    }
    s
}

/// The quote of a reply: a link when its original is in the export.
fn reply(m: &Message, months: &Months) -> String {
    if !truthy(&m.reply_to) && !truthy(&m.reply_text) {
        return String::new();
    }
    let quote = text(&plain(&m.reply_text));
    let target = plain(&m.reply_to);
    match months.get(&target) {
        Some(month) => format!("<div class=\"q\"><a href=\"{month}.html#m{}\">{quote}</a></div>\n", esc(&target)),
        None => format!("<div class=\"q\">{quote}</div>\n"),
    }
}

/// The attachment of a message: a picture, video or audio in place, a link to another file, or a mark.
fn attachment(it: &Item) -> String {
    let m = &it.m;
    let Some(status) = it.status else { return String::new() };
    let name = if truthy(&m.file_name) { plain(&m.file_name) } else { m.kind.clone() };
    let size = m.file_bytes().map_or(String::new(), |b| format!(", {b} bytes"));
    let Some(path) = &it.file_path else {
        let why = if status == "no_profile" { "file not in the export (no profile)" } else { "file not downloaded" };
        return format!("<div class=\"muted\">{why}: {}{}</div>\n", esc(&name), esc(&size));
    };
    let src = format!("../{}", esc(path));
    let thumb = if status == "thumbnail" { "<span class=\"mark\">thumbnail only</span>" } else { "" };
    match (m.kind.as_str(), status) {
        ("photo" | "sticker", _) | (_, "thumbnail") => {
            format!("<img src=\"{src}\" alt=\"{}\" loading=\"lazy\">{thumb}\n", esc(&name))
        }
        ("video", _) => format!("<video src=\"{src}\" controls preload=\"none\"></video>\n"),
        ("voice", _) => format!("<audio src=\"{src}\" controls preload=\"none\"></audio>\n"),
        _ => format!("<div><a href=\"{src}\">{}</a><span class=\"muted\">{}</span></div>\n", esc(&name), esc(&size)),
    }
}
