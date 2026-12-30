//! `export`: chats into a directory a browser opens without viberdb and without a network (spec 003): a table
//! of contents, per chat a subdirectory by its id with pages by month, `messages.jsonl` in the format of
//! `messages`, the details, the copies of the attachments.

mod dir;
mod files;
mod html;
mod merge;
mod pages;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::base::error::Result;
use crate::history::{Attachments, Chat, Data, Message, Named, Period, Query, choose};
use dir::{Listed, Marker};
use files::{Counts, Store};
use pages::{ChatView, Item, Months, Reactions, month_of};

/// Where the history comes from.
pub struct Source<'a> {
    pub data: &'a Data,
    /// where the files are; None for a plain copy (every attachment `no_profile`)
    pub attachments: Option<&'a Attachments>,
    /// the Viber profile: the export is never written inside it
    pub profile: Option<&'a Path>,
    /// the account of the history; an export holds one account
    pub account: &'a str,
    /// avatar files by `contact-<id>` and `chat-<id>` (FR-017)
    pub avatars: &'a HashMap<String, PathBuf>,
}

/// What to export and where.
pub struct Options<'a> {
    pub dir: &'a Path,
    pub since: Option<i64>,
    pub until: Option<i64>,
    pub deleted: bool,
    pub force: bool,
    /// local time of the run
    pub now: &'a str,
    /// what the owner deleted: kept (`keep_own`, the default), or left out everywhere, or in the chats named
    /// by id or exact name (`[backup]` of `config.toml`, spec 020 FR-006)
    pub keep_own: bool,
    pub forget_in: &'a [String],
}

/// The result of a run (FR-014).
#[derive(Debug, Default)]
pub struct Summary {
    pub path: PathBuf,
    pub chats: usize,
    pub messages: usize,
    pub files: Counts,
    pub first: String,
    pub last: String,
}

impl Summary {
    pub fn json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("path".into(), Value::from(crate::base::paths::show(&self.path)));
        m.insert("chats".into(), Value::from(self.chats));
        m.insert("messages".into(), Value::from(self.messages));
        m.insert("files".into(), Value::from(self.files.files));
        m.insert("already".into(), Value::from(self.files.already));
        m.insert("missing".into(), Value::from(self.files.missing));
        m.insert("bytes".into(), Value::from(self.files.bytes));
        m.insert("first".into(), Value::from(self.first.clone()));
        m.insert("last".into(), Value::from(self.last.clone()));
        m
    }
}

/// How far a run is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// the chat being exported, from 1, and how many there are
    pub chat: usize,
    pub chats: usize,
    /// messages of this chat done and all of them (0 while they are read)
    pub done: usize,
    pub of: usize,
    /// the messages are done, the pages of this chat are being written
    pub pages: bool,
    /// files of the run so far
    pub files: usize,
}

/// What a run tells while it goes.
pub enum Event<'a> {
    /// progress and warnings in words (stderr)
    Note(&'a str),
    Step(Step),
}

/// Who listens to a run; an error stops it.
pub type Listener<'a> = dyn FnMut(Event<'_>) -> Result<()> + 'a;

/// Exports `chats` into the directory of `o`.
pub fn run(src: &Source<'_>, chats: &[Chat], o: &Options<'_>, tell: &mut Listener<'_>) -> Result<Summary> {
    Ok(run_with(src, chats, o, (false, tell))?.0)
}

/// Exports `chats` into the directory of `o`, a new one, but the files of messages and the avatars are only
/// listed (the name in the export and where the file is), not copied.
pub fn plan(
    src: &Source<'_>,
    chats: &[Chat],
    o: &Options<'_>,
    tell: &mut Listener<'_>,
) -> Result<(Summary, Vec<(String, PathBuf)>)> {
    run_with(src, chats, o, (true, tell))
}

/// What the chats of a run share.
struct Run<'a, 'b> {
    dir: &'a Path,
    store: Store<'a>,
    sum: Summary,
    step: Step,
    tell: &'a mut Listener<'b>,
}

fn run_with(
    src: &Source<'_>,
    chats: &[Chat],
    o: &Options<'_>,
    (plan, tell): (bool, &mut Listener<'_>),
) -> Result<(Summary, Vec<(String, PathBuf)>)> {
    let (dir, mut marker) = dir::prepare(o.dir, src.profile, o.force, src.account)?;
    dir::remove_parts(&dir, chats.iter().map(|c| c.id).chain(marker.chats.iter().map(|c| c.id)));
    let sum = Summary { path: dir.clone(), chats: chats.len(), ..Default::default() };
    let step = Step { chats: chats.len(), ..Default::default() };
    let mut run = Run { dir: &dir, store: Store::new(&dir, plan), sum, step, tell };
    let period = source_period(src, chats)?;
    for chat in chats {
        let (listed, found) = export_chat(src, (chat, &period), o, &mut run)?;
        (run.tell)(Event::Note(&format!("{}: {} messages", chat.name, listed.messages)))?;
        if found == 0 {
            (run.tell)(Event::Note(&format!("viberdb: no messages of {} in the period", chat.name)))?;
        }
        match marker.chats.iter_mut().find(|c| c.id == listed.id) {
            Some(c) => *c = listed,
            None => marker.chats.push(listed),
        }
    }
    finish(&dir, &mut marker, o.now)?;
    Ok((run.sum, run.store.listed()))
}

/// The shared files, written last: the style, the table of contents, the marker.
fn finish(dir: &Path, marker: &mut Marker, now: &str) -> Result<()> {
    marker.chats.sort_by(|a, b| b.last.cmp(&a.last).then(a.id.cmp(&b.id)));
    dir::write(&dir.join("style.css"), html::STYLE.as_bytes())?;
    dir::write(&dir.join("index.html"), pages::index_page(&marker.chats).as_bytes())?;
    let text = serde_json::to_string_pretty(&dir::marker_json(marker, now))? + "\n";
    dir::write(&dir.join(dir::MARKER), text.as_bytes())
}

/// The messages of a chat with reactions, in time order.
fn read_messages(src: &Source<'_>, chat: &Chat, o: &Options<'_>) -> Result<Vec<Message>> {
    let q = Query {
        chat_ids: Some(&[chat.id]),
        since: o.since,
        until: o.until,
        reactions: true,
        deleted: o.deleted,
        ..Default::default()
    };
    let mut out = Vec::new();
    src.data.messages(&q, |m| {
        out.push(m);
        Ok(())
    })?;
    Ok(out)
}

/// The period of the source (002 FR-024, FR-033): its oldest message, and for a community its own oldest one.
fn source_period(src: &Source<'_>, chats: &[Chat]) -> Result<Period> {
    let mut period = Period::default();
    let oldest = |ids: Option<&[i64]>, each: &mut dyn FnMut(i64)| {
        let q = Query { chat_ids: ids, limit: Some(1), ..Default::default() };
        src.data.messages(&q, |m| {
            each(m.ts_ms());
            Ok(())
        })
    };
    oldest(None, &mut |ts| period.see(ts))?;
    for c in chats.iter().filter(|c| c.kind == "community") {
        oldest(Some(&[c.id]), &mut |ts| period.see_in(c.id, ts))?;
    }
    Ok(period)
}

/// One chat: copies, `messages.jsonl`, pages, `export.json`. Returns its entry of the table of contents and the
/// number of messages the source has for this run.
fn export_chat(
    src: &Source<'_>,
    (chat, period): (&Chat, &Period),
    o: &Options<'_>,
    run: &mut Run<'_, '_>,
) -> Result<(Listed, usize)> {
    let rel = chat.id.to_string();
    let chat_dir = run.dir.join(&rel);
    let (items, counts) = read_items(src, chat, o, &rel, run)?;
    let found = items.iter().filter(|it| it.m.kind != "reaction").count();
    let forget_own = !o.keep_own || o.forget_in.iter().any(|c| *c == rel || *c == chat.name);
    let rule = merge::Rule { period, since: o.since, until: o.until, only_deleted: o.deleted, now: o.now, forget_own };
    let (items, gone) = merge::combine(merge::previous(&chat_dir.join("messages.jsonl"))?, items, &rule);
    write_records(&chat_dir, &items)?;
    let shown: Vec<&Item> = items.iter().filter(|it| it.m.kind != "reaction").collect();
    let avatar = chat_avatar(src, chat, &rel, &mut run.store)?;
    let view = ChatView { name: &chat.name, kind: chat.kind, avatar: &avatar };
    let months = write_months(&view, &shown, &items, &chat_dir, &mut || (run.tell)(Event::Step(run.step)))?;
    for f in &gone {
        run.store.remove(f);
    }
    // a month whose every message left (spec 020) keeps no page with their text
    remove_empty_months(&chat_dir, &months);
    let mut members = Vec::new();
    for id in &chat.others {
        let face = match src.avatars.get(&format!("contact-{id}")) {
            Some(file) => files::copy_avatar(file, &format!("contact-{id}"), &rel, &mut run.store)?,
            None => String::new(),
        };
        members.push((src.data.contact_name(&Value::from(*id)), face));
    }
    let (first, last) = (
        shown.first().map(|it| it.m.time.clone()).unwrap_or_default(),
        shown.last().map(|it| it.m.time.clone()).unwrap_or_default(),
    );
    let details = details(chat, o, shown.len(), &counts, (&first, &last));
    dir::write(&chat_dir.join("index.html"), pages::chat_page(&view, &members, &months, &details).as_bytes())?;
    let info = json!({"chat_id": chat.id, "chat": chat.name, "kind": chat.kind, "members": members.iter().map(|(name, face)| json!({"name": name, "avatar": face})).collect::<Vec<_>>(),
        "since": o.since, "until": o.until, "exported": o.now, "viberdb": env!("CARGO_PKG_VERSION"),
        "messages": shown.len(), "files": {"copied_now": counts.files, "already": counts.already, "missing": counts.missing}});
    dir::write(&chat_dir.join("export.json"), (serde_json::to_string_pretty(&info)? + "\n").as_bytes())?;
    add(&mut run.sum, &counts, shown.len(), (&first, &last));
    Ok((
        Listed {
            id: chat.id,
            name: chat.name.clone(),
            kind: chat.kind.into(),
            messages: shown.len(),
            first,
            last,
            avatar,
        },
        found,
    ))
}

/// The messages of a chat with their files taken into the export, and what happened to the files.
fn read_items(
    src: &Source<'_>,
    chat: &Chat,
    o: &Options<'_>,
    rel: &str,
    run: &mut Run<'_, '_>,
) -> Result<(Vec<Item>, Counts)> {
    let mut counts = Counts::default();
    run.step = Step { chat: run.step.chat + 1, done: 0, of: 0, pages: false, ..run.step };
    (run.tell)(Event::Step(run.step))?;
    let messages = read_messages(src, chat, o)?;
    run.step.of = messages.len();
    let mut items = Vec::with_capacity(messages.len());
    for m in messages {
        items.push(item(src, m, rel, (&mut run.store, &mut counts))?);
        run.step.done += 1;
        run.step.files = run.sum.files.files + counts.files;
        (run.tell)(Event::Step(run.step))?;
    }
    run.step.pages = true;
    (run.tell)(Event::Step(run.step))?;
    Ok((items, counts))
}

fn add(sum: &mut Summary, c: &Counts, messages: usize, (first, last): (&str, &str)) {
    sum.messages += messages;
    sum.files.files += c.files;
    sum.files.already += c.already;
    sum.files.missing += c.missing;
    sum.files.bytes += c.bytes;
    if !first.is_empty() && (sum.first.is_empty() || first < sum.first.as_str()) {
        sum.first = first.to_string();
    }
    if last > sum.last.as_str() {
        sum.last = last.to_string();
    }
}

/// The picture of a chat: its own, for a direct chat the avatar of the other person; "" without one.
fn chat_avatar(src: &Source<'_>, chat: &Chat, rel: &str, store: &mut Store<'_>) -> Result<String> {
    let key = match (chat.kind, chat.others.as_slice()) {
        ("direct", [other]) => format!("contact-{other}"),
        _ => format!("chat-{}", chat.id),
    };
    match src.avatars.get(&key) {
        Some(file) => files::copy_avatar(file, &key, rel, store),
        None => Ok(String::new()),
    }
}

/// The details of a chat on its page (FR-004).
fn details(
    chat: &Chat,
    o: &Options<'_>,
    messages: usize,
    c: &Counts,
    (first, last): (&str, &str),
) -> Vec<(&'static str, String)> {
    vec![
        ("chat", format!("{} ({}, id {})", chat.name, chat.kind, chat.id)),
        ("messages", messages.to_string()),
        ("period", format!("{first} - {last}")),
        ("files", format!("copied {}, already there {}, not in the export {}", c.files, c.already, c.missing)),
        ("exported", format!("{} by viberdb {}", o.now, env!("CARGO_PKG_VERSION"))),
    ]
}

/// A message with its attachment taken into the export (or marked).
fn item(src: &Source<'_>, m: Message, rel: &str, (store, counts): (&mut Store<'_>, &mut Counts)) -> Result<Item> {
    if !m.has_file() || m.kind == "reaction" {
        return Ok(Item { m, status: None, file_path: None });
    }
    let Some(att) = src.attachments else {
        counts.missing += 1;
        return Ok(Item { m, status: Some("no_profile"), file_path: None });
    };
    let (path, found) = att.resolve(&m);
    let c = files::copy(&m, (&path, found), rel, (store, counts))?;
    Ok(Item { m, status: Some(c.status), file_path: c.file_path })
}

/// The record of `messages.jsonl` (FR-003): the record of `messages`, then `file_path` and `status`.
fn record(it: &Item) -> Map<String, Value> {
    let mut r = it.m.json();
    r.insert("file_path".into(), it.file_path.clone().map_or(Value::Null, Value::from));
    r.insert("status".into(), it.status.map_or(Value::Null, Value::from));
    if it.m.kind == "sticker"
        && let Ok(n) = crate::base::json::plain(&it.m.text).trim().parse::<i64>()
    {
        r.insert("sticker_id".into(), Value::from(n));
    }
    r
}

/// Writes `messages.jsonl` of the chat in `chat_dir`.
fn write_records(chat_dir: &Path, items: &[Item]) -> Result<()> {
    let mut lines = String::new();
    for it in items {
        lines += &serde_json::to_string(&record(it))?;
        lines.push('\n');
    }
    dir::write(&chat_dir.join("messages.jsonl"), lines.as_bytes())
}

/// What `forget` removed from one chat of an export: its id, how many messages and files.
pub struct Forgotten {
    pub chat: i64,
    pub messages: usize,
    pub files: usize,
    /// the copied files that could not be removed, and why
    pub left: Vec<(PathBuf, std::io::Error)>,
}

/// The account of the export at `dir`; empty when it does not say.
pub fn account_of(dir: &Path) -> Result<String> {
    Ok(dir::marker_of(dir)?.1.account.trim_start_matches('+').to_string())
}

/// The id of the chat `spec` names in the export at `dir`, by the rules of `Data::resolve_chat` (an export has no
/// phones of its chats); None when it has no such chat.
pub fn find_chat(dir: &Path, spec: &str) -> Result<Option<i64>> {
    let (_, marker) = dir::marker_of(dir)?;
    let count = |c: &Listed| i64::try_from(c.messages).unwrap_or(i64::MAX);
    let named: Vec<Named<'_>> =
        marker.chats.iter().map(|c| Named { id: c.id, name: &c.name, messages: count(c) }).collect();
    Ok(choose(&named, spec, |_, _| false)?.map(|i| named[i].id))
}

/// `forget --export DIR` (spec 020 FR-004): the messages `pick` chooses (it gets the chat id and the message)
/// leave `messages.jsonl`, the pages and the copied files of each chat of the export; the pages are
/// written anew from what stays, the counts of `export.json`, the marker and the contents follow. With
/// `dry_run` only the counts.
pub fn forget(dir: &Path, pick: &dyn Fn(i64, &Message) -> bool, dry_run: bool, now: &str) -> Result<Vec<Forgotten>> {
    let (marker_path, mut marker) = dir::marker_of(dir)?;
    let mut out = Vec::new();
    for c in &mut marker.chats {
        let chat_dir = dir.join(c.id.to_string());
        let (gone, mut items): (Vec<Item>, Vec<Item>) =
            merge::previous(&chat_dir.join("messages.jsonl"))?.into_iter().partition(|it| pick(c.id, &it.m));
        let files: Vec<String> = gone.iter().filter_map(|it| it.file_path.clone()).collect();
        if gone.is_empty() {
            continue;
        }
        out.push(Forgotten {
            chat: c.id,
            messages: gone.iter().filter(|it| it.m.kind != "reaction").count(),
            files: files.len(),
            left: Vec::new(),
        });
        if dry_run {
            continue;
        }
        merge::forget_quotes(&mut items, &gone);
        let shown: Vec<&Item> = items.iter().filter(|it| it.m.kind != "reaction").collect();
        let view = ChatView { name: &c.name, kind: &c.kind, avatar: &c.avatar };
        let months = write_months(&view, &shown, &items, &chat_dir, &mut || Ok(()))?;
        let left: Vec<_> = files
            .iter()
            .map(|f| dir.join(f))
            .filter_map(|f| match std::fs::remove_file(&f) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Some((f, e)),
                _ => None,
            })
            .collect();
        if let Some(o) = out.last_mut() {
            o.left = left;
        }
        remove_empty_months(&chat_dir, &months);
        // the last of the chat: until then a run that was interrupted finds the messages again
        write_records(&chat_dir, &items)?;
        c.messages = shown.len();
        c.first = shown.first().map(|it| it.m.time.clone()).unwrap_or_default();
        c.last = shown.last().map(|it| it.m.time.clone()).unwrap_or_default();
        let info_path = chat_dir.join("export.json");
        if let Ok(text) = std::fs::read_to_string(&info_path)
            && let Ok(mut info) = serde_json::from_str::<Value>(&text)
        {
            info["messages"] = Value::from(shown.len());
            dir::write(&info_path, (serde_json::to_string_pretty(&info)? + "\n").as_bytes())?;
        }
    }
    if !dry_run && !out.is_empty() {
        dir::write(&dir.join("index.html"), pages::index_page(&marker.chats).as_bytes())?;
        dir::write(&marker_path, (serde_json::to_string_pretty(&dir::marker_json(&marker, now))? + "\n").as_bytes())?;
    }
    Ok(out)
}

/// The pages of months in `chat_dir` that are not among `months` any more (a page would keep their text).
fn remove_empty_months(chat_dir: &Path, months: &[(String, usize)]) {
    let Ok(entries) = std::fs::read_dir(chat_dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(month) = name.strip_suffix(".html") else { continue };
        let is_month = month.len() == 7
            && month.as_bytes()[4] == b'-'
            && month.replace('-', "").bytes().all(|b| b.is_ascii_digit());
        if is_month && !months.iter().any(|(m, _)| m == month) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The pages of the months; returns the months with their message counts. `each` hears of every page before it is
/// written, its error stops them.
fn write_months(
    view: &ChatView<'_>,
    shown: &[&Item],
    all: &[Item],
    chat_dir: &Path,
    each: &mut dyn FnMut() -> Result<()>,
) -> Result<Vec<(String, usize)>> {
    let mut by_month: BTreeMap<String, Vec<&Item>> = BTreeMap::new();
    for it in shown {
        by_month.entry(month_of(&it.m.time).to_string()).or_default().push(it);
    }
    let where_is: Months = shown.iter().map(|it| (it.m.key(), month_of(&it.m.time).to_string())).collect();
    let mut reactions: Reactions = HashMap::new();
    for it in all {
        if let Some(target) = it.m.reaction_to() {
            reactions.entry(target.to_string()).or_default().push(it.m.sender.clone());
        }
    }
    let names: Vec<String> = by_month.keys().cloned().collect();
    for (i, (month, items)) in by_month.iter().enumerate() {
        each()?;
        let nav = (i.checked_sub(1).map(|p| names[p].as_str()), names.get(i + 1).map(String::as_str));
        let html = pages::month_page(view, month, nav, items, (&reactions, &where_is));
        dir::write(&chat_dir.join(format!("{month}.html")), html.as_bytes())?;
    }
    Ok(by_month.into_iter().map(|(m, items)| (m, items.len())).collect())
}

#[cfg(test)]
mod tests;
