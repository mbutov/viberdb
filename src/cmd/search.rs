//! `search [TEXT]`: messages whose text or metadata contains TEXT, or that pass the filters, newest first.

use clap::Args;
use serde_json::Value;

use super::chats::Kind;
use super::{Ctx, Status, render, time_arg};
use crate::base::error::{Result, fail};
use crate::history::{Author, Data, Hit, Matcher, Mode, Query};
use crate::out::{Row, Sink};
use crate::viber::codes::{TYPE_NAMES, TypeSet};

#[derive(Args)]
pub struct Params {
    /// what to look for; without it at least one filter is needed
    pub text: Option<String>,
    /// only this chat (id, name, part of the name or phone of a direct chat)
    #[arg(long)]
    pub chat: Option<String>,
    /// only chats of this kind
    #[arg(long, value_enum)]
    pub kind: Option<Kind>,
    /// only messages of this author: a contact (id, name, part of the name, phone) or me
    #[arg(long, value_name = "CONTACT|me")]
    pub from: Option<String>,
    /// only messages of these types (text, photo, file, link, ...), comma separated or repeated
    #[arg(long = "type", value_name = "TYPE", value_delimiter = ',')]
    pub types: Vec<String>,
    /// only messages deleted in Viber (type deleted, or marked in a backup copy)
    #[arg(long)]
    pub deleted: bool,
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// at most N matches
    #[arg(long, default_value_t = 200)]
    pub limit: i64,
    /// also match anywhere in the JSON metadata of messages (keys and technical values too)
    #[arg(long)]
    pub meta: bool,
    /// whole words only
    #[arg(long, conflicts_with_all = ["forms", "fuzzy"])]
    pub word: bool,
    /// TEXT is a regular expression (case-insensitive, no backreferences or lookaround)
    #[arg(long, conflicts_with_all = ["forms", "fuzzy"])]
    pub regex: bool,
    /// any form of the words of TEXT (Russian and English)
    #[arg(long, conflicts_with = "fuzzy")]
    pub forms: bool,
    /// the words of TEXT with typos: 1 edit, 2 in words longer than 7 letters, none up to 3 letters
    #[arg(long)]
    pub fuzzy: bool,
}

impl Params {
    fn text(&self) -> Option<&str> {
        self.text.as_deref().filter(|t| !t.is_empty())
    }

    fn mode(&self) -> Mode {
        match (self.regex, self.word, self.forms, self.fuzzy) {
            (true, words, _, _) => Mode::Regex { words },
            (_, true, _, _) => Mode::Words,
            (_, _, true, _) => Mode::Forms,
            (_, _, _, true) => Mode::Fuzzy,
            _ => Mode::Substring,
        }
    }

    /// Whether a filter is given: without one and without a text the search would list everything.
    fn filtered(&self) -> bool {
        let given = |o: &Option<String>| o.as_deref().is_some_and(|s| !s.is_empty());
        given(&self.chat)
            || self.kind.is_some()
            || given(&self.from)
            || !self.types.is_empty()
            || self.deleted
            || given(&self.since)
            || given(&self.until)
    }
}

/// `--type`: the codes of the names; an unknown name or `reaction` fails with the list.
fn types(names: &[String]) -> Result<Option<TypeSet>> {
    if names.is_empty() {
        return Ok(None);
    }
    let mut set = TypeSet::default();
    for n in names.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
        if !set.add(n) {
            return fail(format!("unknown type '{n}'; types: {}", TYPE_NAMES.join(", ")));
        }
    }
    Ok(Some(set))
}

/// `--chat` and `--kind`: the chats to look in, None for all.
fn chats(data: &Data, p: &Params) -> Result<Option<Vec<i64>>> {
    let one = p.chat.as_deref().filter(|c| !c.is_empty()).map(|c| data.resolve_chat(c)).transpose()?;
    let Some(kind) = p.kind else { return Ok(one.map(|c| vec![c.id])) };
    let kind = kind.as_str();
    Ok(Some(match one {
        Some(c) => {
            if c.kind == kind {
                vec![c.id]
            } else {
                Vec::new()
            }
        }
        None => data.chats()?.iter().filter(|c| c.kind == kind).map(|c| c.id).collect(),
    }))
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    if p.text().is_none() && !p.filtered() {
        return fail("search needs TEXT or a filter (--chat, --kind, --from, --type, --since, --until, --deleted)");
    }
    if p.text().is_none() && p.mode() != Mode::Substring {
        return fail("--word, --regex, --forms and --fuzzy need TEXT");
    }
    let types = types(&p.types)?;
    let matcher = p.text().map(|t| Matcher::new(t, p.mode(), p.meta)).transpose()?;
    let o = ctx.open(sink)?;
    let ids = chats(&o.data, p)?;
    let from: Option<Author> = p.from.as_deref().map(|f| o.data.resolve_author(f)).transpose()?;
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        matcher: matcher.as_ref(),
        limit: Some(p.limit),
        newest_first: true,
        from: from.as_ref(),
        types: types.as_ref(),
        deleted: p.deleted,
        ..Default::default()
    };
    let one_chat = ids.as_ref().is_some_and(|i| i.len() == 1);
    let mut shown = 0;
    let total = o.data.search(&q, |h| {
        shown += 1;
        sink.record(&record(&h, !one_chat))
    })?;
    if total > shown {
        sink.note(&format!("viberdb: {total} matches, {shown} shown (--limit)"));
    }
    Ok(Status::Ok)
}

/// The record of a match: the message, then `hit`, `block` (null without context) and `match`.
fn record(h: &Hit, with_chat: bool) -> Row {
    let mut json = h.message.json();
    json.insert("hit".into(), Value::Bool(true));
    json.insert("block".into(), Value::Null);
    json.insert("match".into(), h.field.map_or(Value::Null, Value::from));
    Row { json, text: render::message(&h.message, with_chat, None) }
}
