//! `messages CHAT`: one chat in time order.

use clap::Args;

use super::{Ctx, Status, render, time_arg};
use crate::base::error::Result;
use crate::history::{Message, Query};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// chat id, name, part of the name or phone of a direct chat
    pub chat: String,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// only the last N messages
    #[arg(long, value_name = "N")]
    pub last: Option<i64>,
    /// include reactions (likes)
    #[arg(long)]
    pub reactions: bool,
    /// resolve local paths of attachments
    #[arg(long)]
    pub files: bool,
    /// only messages deleted in Viber (type deleted, or marked in a backup copy)
    #[arg(long)]
    pub deleted: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let chat = o.data.resolve_chat(&p.chat)?;
    let att = if p.files { o.attachments() } else { None };
    if p.files && att.is_none() {
        sink.note("viberdb: --files needs a profile (not --plain): no local paths");
    }
    let last = p.last.filter(|&n| n != 0);
    let q = Query {
        chat_ids: Some(&[chat.id]),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        limit: last,
        reactions: p.reactions,
        newest_first: last.is_some(),
        deleted: p.deleted,
        ..Default::default()
    };
    let mut rows = Vec::new();
    o.data.messages(&q, |m| {
        rows.push(m);
        Ok(())
    })?;
    if last.is_some() {
        rows.reverse();
    }
    let files: &[&str] = if att.is_some() { &["local_path"] } else { &[] };
    sink.columns(&Message::columns(files));
    sink.heading(&format!("# {} (chat {}, {})", chat.name, chat.id, chat.kind));
    for mut m in rows {
        if let Some(att) = &att
            && m.has_file()
        {
            m.local_path = Some(att.resolve(&m).0);
        }
        let text = render::message(&m, false, m.local_path.as_deref());
        sink.record(&Row { json: m.json(), text })?;
    }
    Ok(Status::Ok)
}
