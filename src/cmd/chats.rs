//! `chats`: ids, names, kinds, message counts, last activity; newest first.

use clap::{Args, ValueEnum};

use super::render::chars;
use super::{Ctx, Status};
use crate::base::error::Result;
use crate::base::json::field;
use crate::history::{Chat, Data, Grep};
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

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let grep = p.grep.as_deref().filter(|g| !g.is_empty()).map(Grep::new);
    let mut n = 0;
    for c in o.data.chats()? {
        let Some(matched) = wanted(&o.data, grep.as_ref(), p, c) else { continue };
        let mut d = c.json();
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
