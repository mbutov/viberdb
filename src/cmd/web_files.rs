//! The files the web interface serves (spec 022 research R7): the file or thumbnail of one message and the
//! avatar of a chat or contact, found by the rules of `attachments` and `export`. No path comes from outside:
//! a message is named by its chat, time and token, an avatar by its id.

use std::collections::HashMap;
use std::path::PathBuf;

use super::ctx::{Ctx, Origin};
use crate::backup;
use crate::base::error::Result;
use crate::history::Query;
use crate::out::Sink;

/// The file (or with `thumb` the thumbnail) of the message of `chat` at `ts` (ms) with `token`, and the name to
/// give it; None when the history has no such message or the file is not there.
pub fn message_file(
    ctx: &Ctx,
    sink: &mut dyn Sink,
    (chat, ts, token): (i64, i64, &str),
    thumb: bool,
) -> Result<Option<(PathBuf, String)>> {
    let o = ctx.open(sink)?;
    let Some(att) = o.attachments() else { return Ok(None) };
    let ids = [chat];
    let q = Query { chat_ids: Some(&ids), since: Some(ts), until: Some(ts), ..Query::default() };
    let mut found = None;
    o.data.messages(&q, |m| {
        if found.is_none() && m.token.to_string().trim_matches('"') == token && m.ts_ms() == ts {
            found = Some(m);
        }
        Ok(())
    })?;
    let Some(m) = found else { return Ok(None) };
    let path = if thumb { att.thumbnail(&m) } else { att.file(&m).or_else(|| att.thumbnail(&m)) };
    let name = m.file_name.as_str().filter(|n| !n.is_empty()).map_or_else(
        || path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        str::to_string,
    );
    Ok(path.map(|p| (p, name)))
}

/// The avatar of a chat (for a direct chat without its own picture, the other person's) or of a contact:
/// `what` is `chat` or `contact`.
pub fn avatar(ctx: &Ctx, sink: &mut dyn Sink, what: &str, id: i64) -> Result<Option<PathBuf>> {
    let o = ctx.open(sink)?;
    let files: HashMap<String, PathBuf> = match &o.origin {
        Origin::Live(l) => o.data.avatar_files(&l.account.dir)?.into_iter().collect(),
        Origin::Backup { dir, entry } => backup::manifest::avatar_files(dir, &entry.files),
        Origin::Plain => return Ok(None),
    };
    let mut keys = vec![format!("{what}-{id}")];
    if what == "chat"
        && let Some(chat) = o.data.chats()?.iter().find(|c| c.id == id)
        && let ("direct", [other]) = (chat.kind, chat.others.as_slice())
    {
        keys.push(format!("contact-{other}"));
    }
    Ok(keys.iter().find_map(|k| files.get(k).cloned()))
}
