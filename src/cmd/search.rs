//! `search [TEXT]`: messages whose text or metadata contains TEXT, or that pass the filters, newest first;
//! with the messages around them, or a summary by chat.

mod summary;

use std::collections::HashMap;

use clap::{Args, ValueEnum};
use serde_json::Value;

use super::chats::Kind;
use super::{Ctx, Status, render, time_arg};
use crate::base::error::{Result, fail};
use crate::history::{Author, Data, Hit, Key, Matcher, Mode, Query};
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
    /// N messages of the same chat before and after each match
    #[arg(long, value_name = "N")]
    pub context: Option<usize>,
    /// N messages before each match (instead of --context)
    #[arg(long, value_name = "N")]
    pub context_before: Option<usize>,
    /// N messages after each match (instead of --context)
    #[arg(long, value_name = "N")]
    pub context_after: Option<usize>,
    /// oldest first
    #[arg(long)]
    pub oldest: bool,
    /// a row per chat (matches, first, last) instead of the messages; --limit limits the rows
    #[arg(long, conflicts_with_all = ["context", "context_before", "context_after"])]
    pub summary: bool,
    /// what --summary groups by
    #[arg(long, value_enum, value_name = "DIMENSION", default_value = "chat", requires = "summary")]
    pub by: By,
}

/// The dimension of `--summary`.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum By {
    Chat,
}

impl Params {
    fn text(&self) -> Option<&str> {
        self.text.as_deref().filter(|t| !t.is_empty())
    }

    /// The messages before and after each match.
    fn around(&self) -> (usize, usize) {
        let n = self.context.unwrap_or(0);
        (self.context_before.unwrap_or(n), self.context_after.unwrap_or(n))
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
        limit: (!p.summary).then_some(p.limit),
        newest_first: !p.oldest,
        from: from.as_ref(),
        types: types.as_ref(),
        deleted: p.deleted,
        ..Default::default()
    };
    if p.summary {
        return summary::run(&o.data, &q, p.limit, sink);
    }
    let with_chat = !ids.as_ref().is_some_and(|i| i.len() == 1);
    let (before, after) = p.around();
    let mut hits = Vec::new();
    let total = o.data.search(&q, |h| {
        if before + after == 0 {
            return sink.record(&record(&h, None, true, with_chat));
        }
        hits.push(h);
        Ok(())
    })?;
    let shown = usize::try_from(p.limit).ok().filter(|&l| l > 0).map_or(total, |l| total.min(l));
    if before + after > 0 {
        context(&o.data, &hits, (before, after), with_chat, sink)?;
    }
    if total > shown {
        sink.note(&format!("viberdb: {total} matches, {shown} shown (--limit)"));
    }
    Ok(Status::Ok)
}

/// The matches with the messages around them, block by block (FR-010): `--` between blocks in the text.
fn context(data: &Data, hits: &[Hit], around: (usize, usize), with_chat: bool, sink: &mut dyn Sink) -> Result<()> {
    let keys: Vec<(i64, Key)> = hits
        .iter()
        .map(|h| (h.message.chat_id.as_i64().unwrap_or(0), (h.message.ts_ms(), h.message.event_id)))
        .collect();
    let found: HashMap<i64, &Hit> = hits.iter().map(|h| (h.message.event_id, h)).collect();
    for (n, b) in data.blocks(&keys, around.0, around.1)?.iter().enumerate() {
        if n > 0 {
            sink.header("--")?;
        }
        data.block(b, |m| match found.get(&m.event_id) {
            Some(h) => sink.record(&record(h, Some(n + 1), true, with_chat)),
            None => sink.record(&record(&Hit { message: m, field: None }, Some(n + 1), false, with_chat)),
        })?;
    }
    Ok(())
}

/// The record of a match or (without a field, in a block) of context: the message, then `hit`, `block`
/// and `match`; in the text of a block `* ` marks a match.
fn record(h: &Hit, block: Option<usize>, hit: bool, with_chat: bool) -> Row {
    let mut json = h.message.json();
    json.insert("hit".into(), Value::Bool(hit));
    json.insert("block".into(), block.map_or(Value::Null, Value::from));
    json.insert("match".into(), h.field.map_or(Value::Null, Value::from));
    let text = render::message(&h.message, with_chat, None);
    let text = match block {
        Some(_) => format!("{} {}", if hit { "*" } else { " " }, text.replace("\n    ", "\n      ")),
        None => text,
    };
    Row { json, text }
}
