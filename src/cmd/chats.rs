//! `chats`: ids, names, kinds, message counts, last activity; newest first.

use clap::{Args, ValueEnum};

use super::render::chars;
use super::{Ctx, Status};
use std::collections::HashMap;

use crate::base::error::{Result, fail};
use crate::base::json::field;
use crate::history::{Author, Chat, Data, Grep};
use crate::out::{Row, Sink};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    Group,
    Direct,
    Community,
}

impl Kind {
    /// The `kind` of a chat record.
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Group => "group",
            Kind::Direct => "direct",
            Kind::Community => "community",
        }
    }
}

#[derive(Args)]
pub struct Params {
    /// the name, the phone (in any form) or a member of the chat contains TEXT
    #[arg(long, value_name = "TEXT")]
    pub grep: Option<String>,
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// also chats without messages
    #[arg(long)]
    pub all: bool,
    #[arg(long)]
    pub limit: Option<usize>,
    /// only the chats this contact is in (id, name, part of the name, phone), with its role
    #[arg(long, value_name = "CONTACT")]
    pub member: Option<String>,
    /// also the beginning of the last message of each chat (`preview`, `preview_type`; the web interface)
    #[arg(long)]
    pub preview: bool,
}

/// The characters of `preview`, at most.
const PREVIEW: usize = 80;

/// The beginning of the last message of a chat and its type (spec 022 FR-006): its text, else its file name.
fn preview(data: &Data, chat: i64) -> Result<Option<(String, String)>> {
    let ids = [chat];
    let q = crate::history::Query { chat_ids: Some(&ids), newest_first: true, limit: Some(1), ..Default::default() };
    let mut out = None;
    data.messages(&q, |m| {
        let text = m.text.as_str().filter(|t| !t.is_empty()).or_else(|| m.file_name.as_str()).unwrap_or_default();
        let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(PREVIEW).collect();
        out = Some((line, m.kind.clone()));
        Ok(())
    })?;
    Ok(out)
}

/// Whether a chat is listed, and with --grep what it matched by.
fn wanted(data: &Data, grep: Option<&Grep>, p: &Params, c: &Chat) -> Option<Option<&'static str>> {
    let matched = match grep {
        Some(g) => Some(data.chat_grep(c, g)?),
        None => None,
    };
    let kind = p.kind.map_or(c.kind, Kind::as_str);
    (c.kind == kind && (p.all || c.messages != 0)).then_some(matched)
}

/// `--member`: the role of the contact (any of its contacts) in each chat it is in (spec 008 FR-006).
fn member_roles(data: &Data, spec: &str) -> Result<HashMap<i64, String>> {
    let ids = match data.resolve_author(spec)? {
        Author::Contacts(ids) => ids,
        Author::Me => return fail("--member needs another person; every chat has you"),
    };
    let mut out = HashMap::new();
    for ((chat, contact), role) in data.roles()? {
        if ids.contains(&contact) {
            out.insert(chat, super::members::role_name(role));
        }
    }
    Ok(out)
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let grep = p.grep.as_deref().filter(|g| !g.is_empty()).map(Grep::new);
    let roles = p.member.as_deref().filter(|m| !m.is_empty()).map(|m| member_roles(&o.data, m)).transpose()?;
    let mut columns = Chat::COLUMNS.to_vec();
    for (given, cols) in [
        (roles.is_some(), &["role"][..]),
        (p.preview, &["preview", "preview_type"][..]),
        (grep.is_some(), &["match"][..]),
    ] {
        if given {
            columns.extend(cols);
        }
    }
    sink.columns(&columns);
    let mut n = 0;
    for c in o.data.chats()? {
        let Some(matched) = wanted(&o.data, grep.as_ref(), p, c) else { continue };
        let role = match &roles {
            Some(r) => match r.get(&c.id) {
                Some(role) => Some(role.clone()),
                None => continue,
            },
            None => None,
        };
        let mut d = c.json();
        if let Some(role) = role {
            d.insert("role".into(), role.into());
        }
        if p.preview
            && let Some((text, kind)) = preview(&o.data, c.id)?
        {
            d.insert("preview".into(), text.into());
            d.insert("preview_type".into(), kind.into());
        }
        let phones = field(&d, "phones");
        let mut text = format!(
            "{:>6}  {:6}  {:>6}  {:16}  {}{}",
            c.id,
            c.kind,
            c.messages,
            chars(&c.last, 16),
            c.name,
            if phones.is_empty() { String::new() } else { format!("  {phones}") }
        );
        if let Some(m) = matched {
            text += &format!("  [{m}]");
            d.insert("match".into(), m.into());
        }
        sink.record(&Row { json: d, text })?;
        n += 1;
        if p.limit.is_some_and(|l| l > 0 && n >= l) {
            break;
        }
    }
    Ok(Status::Ok)
}
