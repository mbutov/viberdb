//! `search TEXT`: messages whose text or metadata contains TEXT, newest first.

use clap::Args;

use super::{Ctx, Status, render, time_arg};
use crate::base::error::Result;
use crate::history::Query;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    pub text: String,
    #[arg(long)]
    pub chat: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    #[arg(long, default_value_t = 200)]
    pub limit: i64,
    /// also match anywhere in the JSON metadata of messages (keys and technical values too)
    #[arg(long)]
    pub meta: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.source.open(sink)?;
    let ids = match &p.chat {
        Some(c) => Some(vec![o.data.resolve_chat(c)?.id]),
        None => None,
    };
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        text: Some(&p.text),
        limit: Some(p.limit),
        newest_first: true,
        meta: p.meta,
        ..Default::default()
    };
    o.data.messages(&q, |m| {
        let text = render::message(&m, ids.is_none(), None);
        sink.record(&Row { json: m.json(), text })
    })?;
    Ok(Status::Ok)
}
