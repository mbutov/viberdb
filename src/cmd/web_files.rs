//! The files the web interface serves (spec 022 research R7): the file or thumbnail of one message and the
//! avatar of a chat or contact, found by the rules of `attachments` and `export`, and the avatars a backup copy
//! kept of one (spec 002 FR-028: a new avatar is added, the old one stays). No path comes from outside: a message
//! is named by its chat, time and token, an avatar by its id and its number in the copy.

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

/// The avatars a backup copy kept of a chat or contact (`what` is `chat` or `contact`), oldest first: when each
/// was added and its file. Empty for a source that is not a backup copy.
pub fn kept_avatars(ctx: &Ctx, sink: &mut dyn Sink, what: &str, id: i64) -> Result<Vec<(String, PathBuf)>> {
    let o = ctx.open(sink)?;
    let Origin::Backup { dir, entry } = &o.origin else { return Ok(Vec::new()) };
    Ok(kept_of(dir, &entry.files, &format!("{what}-{id}")))
}

/// The avatars of `key` in the files of a copy, in the order they were added.
fn kept_of(dir: &std::path::Path, files: &[backup::manifest::FileEntry], key: &str) -> Vec<(String, PathBuf)> {
    files
        .iter()
        .filter(|f| f.kind == "avatar" && f.key == key)
        .map(|f| (f.added.clone(), backup::manifest::path_in(dir, &f.path)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::manifest::FileEntry;

    #[test]
    fn kept_avatars_are_those_of_the_key_in_the_order_added() {
        let f = |key: &str, kind: &str, path: &str, added: &str| FileEntry {
            path: path.into(),
            kind: kind.into(),
            key: key.into(),
            added: added.into(),
            ..FileEntry::default()
        };
        let files = [
            f("contact-2", "avatar", "avatars/contact-2-1.jpg", "2026-12-01 10:00:00"),
            f("contact-3", "avatar", "avatars/contact-3-1.jpg", "2026-12-02 10:00:00"),
            f("contact-2", "file", "files/x", "2026-12-03 10:00:00"),
            f("contact-2", "avatar", "avatars/contact-2-2.jpg", "2026-12-04 10:00:00"),
        ];
        let dir = std::path::Path::new("/copy");
        let got = kept_of(dir, &files, "contact-2");
        let added: Vec<&str> = got.iter().map(|(a, _)| a.as_str()).collect();
        assert_eq!(added, ["2026-12-01 10:00:00", "2026-12-04 10:00:00"]);
        assert!(got[1].1.ends_with("avatars/contact-2-2.jpg"), "{:?}", got[1].1);
    }
}
