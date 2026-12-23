//! `chats`: ids, names, kinds, message counts, last activity; newest first.

use clap::{Args, ValueEnum};

use super::render::chars;
use super::{Ctx, Status, grep_hit};
use crate::base::error::Result;
use crate::base::json::field;
use crate::history::Chat;
use crate::out::{Row, Sink};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Kind {
    Group,
    Direct,
}

#[derive(Args)]
pub struct Params {
    /// name or phone contains TEXT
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

/// Whether a chat is listed.
fn wanted(p: &Params, c: &Chat) -> bool {
    if let Some(g) = p.grep.as_deref().filter(|g| !g.is_empty())
        && !grep_hit(g, &c.name, c.phones.iter().map(String::as_str))
    {
        return false;
    }
    let kind = match p.kind {
        Some(Kind::Group) => "group",
        Some(Kind::Direct) => "direct",
        None => c.kind,
    };
    c.kind == kind && (p.all || c.messages != 0)
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.source.open(sink)?;
    for (n, c) in o.data.chats()?.iter().filter(|c| wanted(p, c)).enumerate() {
        let d = c.json();
        let phones = field(&d, "phones");
        let text = format!(
            "{:>6}  {:6}  {:>6}  {:16}  {}{}",
            c.id,
            c.kind,
            c.messages,
            chars(&c.last, 16),
            c.name,
            if phones.is_empty() { String::new() } else { format!("  {phones}") }
        );
        sink.record(&Row { json: d, text })?;
        if p.limit.is_some_and(|l| l > 0 && n + 1 >= l) {
            break;
        }
    }
    Ok(Status::Ok)
}
