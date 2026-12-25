//! `forget DIR`: chosen messages leave a backup copy and the deletion journal of the cache (spec 020 US2).

use clap::Args;

use super::{Status, time_arg};
use crate::backup;
use crate::base::error::{Result, fail};
use crate::base::json::plain;
use crate::base::paths::{abspath, expand_user};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the backup copy (made by `viberdb backup DIR`)
    #[arg(value_name = "DIR")]
    pub dir: String,
    /// a chat: id, name, part of the name or phone of a direct chat (repeatable)
    #[arg(long, value_name = "CHAT")]
    pub chat: Vec<String>,
    /// YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// one message by its token (repeatable)
    #[arg(long = "message", value_name = "TOKEN")]
    pub messages: Vec<i64>,
    /// only what the owner deleted: deleted for themselves, or their own message deleted for everyone
    #[arg(long)]
    pub deleted_by_me: bool,
    /// print what would be removed, change nothing
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let given =
        !p.chat.is_empty() || p.since.is_some() || p.until.is_some() || !p.messages.is_empty() || p.deleted_by_me;
    if !given {
        return fail("forget needs at least one of --chat, --since, --until, --message, --deleted-by-me");
    }
    let dir = abspath(expand_user(&p.dir));
    let filter = backup::forget::Filter {
        chats: &p.chat,
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        tokens: &p.messages,
        deleted_by_me: p.deleted_by_me,
    };
    let outcome = backup::forget::run(&dir, &filter, p.dry_run, &crate::store::cache::default_dir())?;
    for line in &outcome.notes {
        sink.note(line);
    }
    let verb = if p.dry_run { "would remove" } else { "removed" };
    for r in &outcome.rows {
        let f = |k: &str| plain(r.get(k).unwrap_or(&serde_json::Value::Null));
        let text = format!("{}: {}: {verb} {}", f("account"), f("place"), f("removed"));
        sink.record(&Row { json: r.clone(), text })?;
    }
    Ok(Status::Ok)
}
