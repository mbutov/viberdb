//! `messages CHAT`: one chat in time order.

use clap::Args;
use serde_json::Value;

use super::{Ctx, Status, render, time_arg};
use crate::base::error::Result;
use crate::history::{Attachments, Query, has_file};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// chat id, name, part of the name or phone of a direct chat
    pub chat: String,
    /// YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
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
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.source.open(sink)?;
    let chat = o.data.resolve_chat(&p.chat)?;
    let att = match (&o.profile, &o.account, &o.backup) {
        _ if !p.files => None,
        (Some(prof), Some(acc), _) => Some(Attachments::new(prof, acc)),
        (_, _, Some((dir, entry))) => Some(Attachments::in_backup(dir, &entry.files)),
        _ => None,
    };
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
    sink.heading(&format!("# {} (chat {}, {})", chat.name, chat.id, chat.kind));
    for mut m in rows {
        let path = match &att {
            Some(att) if has_file(&m) => Some(att.resolve(&m).0),
            _ => None,
        };
        if let Some(p) = &path {
            m.insert("local_path".into(), Value::from(p.clone()));
        }
        let text = render::message(&m, false, path.as_deref());
        sink.record(&Row { json: m, text })?;
    }
    Ok(Status::Ok)
}
