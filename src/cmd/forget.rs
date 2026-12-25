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
    #[arg(value_name = "DIR", required_unless_present = "exports")]
    pub dir: Option<String>,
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
    /// an export directory (made by `viberdb export`) to forget the messages in too (repeatable)
    #[arg(long = "export", value_name = "DIR")]
    pub exports: Vec<String>,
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
    let filter = backup::forget::Filter {
        chats: &p.chat,
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        tokens: &p.messages,
        deleted_by_me: p.deleted_by_me,
    };
    let mut rows = Vec::new();
    if let Some(d) = &p.dir {
        let dir = abspath(expand_user(d));
        let outcome = backup::forget::run(&dir, &filter, p.dry_run, &crate::store::cache::default_dir())?;
        for line in &outcome.notes {
            sink.note(line);
        }
        rows = outcome.rows;
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for e in &p.exports {
        let dir = abspath(expand_user(e));
        for f in crate::export::forget(&dir, &|chat, name, m| filter.picks_in_export(chat, name, m), p.dry_run, &now)? {
            let mut r = serde_json::Map::new();
            r.insert("account".into(), crate::base::paths::show(&dir).into());
            r.insert("place".into(), format!("export chat {}", f.chat).into());
            r.insert("removed".into(), f.messages.into());
            r.insert("files".into(), f.files.into());
            rows.push(r);
        }
    }
    let verb = if p.dry_run { "would remove" } else { "removed" };
    for r in &rows {
        let f = |k: &str| plain(r.get(k).unwrap_or(&serde_json::Value::Null));
        let text = format!("{}: {}: {verb} {}", f("account"), f("place"), f("removed"));
        sink.record(&Row { json: r.clone(), text })?;
    }
    Ok(Status::Ok)
}
