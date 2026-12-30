//! The update of an export (spec 003 FR-008, FR-015, FR-021, research R6): the previous `messages.jsonl` of a
//! chat is its previous state; a run keeps every message it had, takes the new state of the messages the source
//! still has, and marks "deleted in Viber" the ones the source lost inside its period.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};

use super::pages::Item;
use crate::base::error::{Result, fail};
use crate::history::{Call, Deletion, Message, Period};

/// What decides whether a lost message was deleted.
pub struct Rule<'a> {
    /// the period of the source (002 FR-024, FR-033)
    pub period: &'a Period,
    /// the period of this run (`--since`, `--until`, epoch ms)
    pub since: Option<i64>,
    pub until: Option<i64>,
    /// `--deleted`: the source holds only deleted messages, a lost message means nothing
    pub only_deleted: bool,
    /// local time of the run: when a deletion is noticed
    pub now: &'a str,
    /// what the owner deleted leaves the export of this chat (spec 020 FR-006)
    pub forget_own: bool,
}

impl Rule<'_> {
    fn lost_means_deleted(&self, m: &Message) -> bool {
        let ts = m.ts_ms();
        !self.only_deleted
            && self.since.is_none_or(|s| ts >= s)
            && self.until.is_none_or(|u| ts < u)
            && self.period.contains(m.chat_id.as_i64().unwrap_or(0), ts)
    }

    /// The owner deleted it (spec 020 FR-001): lost (`me`), or the owner's own message deleted for everyone.
    fn own(m: &Message, scope: &str) -> bool {
        scope == "me" || (scope == "everyone" && m.outgoing)
    }

    fn mark(&self, scope: &str) -> Option<Deletion> {
        Some(Deletion { noticed: self.now.to_string(), scope: scope.to_string() })
    }
}

/// The items of the previous `messages.jsonl`, empty when there is none.
pub fn previous(path: &Path) -> Result<Vec<Item>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        // it may hold messages Viber has no more: not a new export
        Err(e) => return fail(format!("{}: {e}; remove the file to export the chat anew", path.display())),
    };
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        match serde_json::from_str::<Map<String, Value>>(line) {
            Ok(v) => out.push(item_of(&v)),
            Err(e) => {
                return fail(format!("{}:{}: {e}; remove the file to export the chat anew", path.display(), n + 1));
            }
        }
    }
    Ok(out)
}

/// `forget`: the text of the messages `gone` leaves the replies and the pins that repeat it.
pub fn forget_quotes(items: &mut [Item], gone: &[Item]) {
    let tokens: HashSet<i64> = gone.iter().filter_map(|it| it.m.token.as_i64()).filter(|t| *t != 0).collect();
    let texts: HashSet<&str> = gone.iter().filter_map(|it| it.m.text.as_str()).filter(|t| !t.is_empty()).collect();
    for m in items.iter_mut().map(|it| &mut it.m) {
        if m.reply_to.as_i64().is_some_and(|t| tokens.contains(&t)) {
            m.reply_text = Value::Null;
        }
        // the record of a pin does not say which message it pins
        if m.kind == "pin" && m.text.as_str().is_some_and(|t| texts.contains(t)) {
            m.text = Value::Null;
        }
    }
}

/// A record of `messages.jsonl` back as an item.
fn item_of(v: &Map<String, Value>) -> Item {
    let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let val = |k: &str| v.get(k).cloned().unwrap_or(Value::Null);
    let deleted = v
        .get("deleted_in_viber")
        .and_then(Value::as_str)
        .map(|noticed| Deletion { noticed: noticed.to_string(), scope: s("deleted_for") });
    let m = Message {
        time: s("time"),
        ts: val("ts"),
        chat_id: val("chat_id"),
        chat: s("chat"),
        outgoing: v.get("outgoing").and_then(Value::as_bool).unwrap_or(false),
        sender: s("sender"),
        sender_phone: v.get("sender_phone").and_then(Value::as_str).map(str::to_string),
        sender_id: v.get("sender_id").and_then(Value::as_i64),
        kind: s("type"),
        text: val("text"),
        token: val("token"),
        reply_to: val("reply_to"),
        reply_text: val("reply_text"),
        file_name: val("file_name"),
        file_size: val("file_size"),
        file_md5: s("file_md5"),
        payload_path: val("payload_path"),
        thumbnail_path: val("thumbnail_path"),
        edit_of: v.get("edit_of").cloned(),
        edited: v.get("edited").and_then(Value::as_bool).unwrap_or(false),
        forwarded: v.get("forwarded").and_then(Value::as_bool),
        deleted,
        local_path: None,
        call: v.contains_key("call_status").then(|| Call::new(val("call_type"), val("call_status"), val("duration"))),
        ..Default::default()
    };
    let status = match v.get("status").and_then(Value::as_str) {
        Some("file") => Some("file"),
        Some("thumbnail") => Some("thumbnail"),
        Some("missing") => Some("missing"),
        Some("no_profile") => Some("no_profile"),
        _ => None,
    };
    Item { m, status, file_path: v.get("file_path").and_then(Value::as_str).map(str::to_string) }
}

/// The messages of the export after this run, in time order: the source as it is now, the previous messages
/// it lost (marked when the rule says so), the previous messages outside this run; and the copied files of
/// the messages the owner deleted that left it (relative to the export directory, spec 020).
pub fn combine(previous: Vec<Item>, now: Vec<Item>, rule: &Rule<'_>) -> (Vec<Item>, Vec<String>) {
    let mut fresh: HashMap<String, Item> = now.into_iter().map(|it| (it.m.key(), it)).collect();
    let mut out = Vec::new();
    let mut gone = Vec::new();
    for mut p in previous {
        let key = p.m.key();
        // a mark of an earlier run on what the owner deleted, where it is to leave now
        if rule.forget_own && p.m.deleted.as_ref().is_some_and(|d| Rule::own(&p.m, &d.scope)) {
            gone.extend(p.file_path.take());
            if let Some(n) = fresh.remove(&key) {
                out.push(n);
            }
            continue;
        }
        match fresh.remove(&key) {
            // the owner erased their own message for everyone and it is to leave: no old content
            Some(n) if n.m.kind == "deleted" && p.m.kind != "deleted" && rule.forget_own && p.m.outgoing => {
                gone.extend(p.file_path.take());
                out.push(n);
            }
            // Viber erased the message for everyone: the old content stays (FR-015)
            Some(n) if n.m.kind == "deleted" && p.m.kind != "deleted" => {
                if p.m.deleted.is_none() {
                    p.m.deleted = rule.mark("everyone");
                }
                out.push(p);
            }
            Some(mut n) => {
                if n.m.deleted.is_none() {
                    n.m.deleted = p.m.deleted;
                }
                out.push(n);
            }
            // a reaction taken back is gone; a message keeps its place
            None if p.m.kind == "reaction" => {}
            None => {
                if p.m.deleted.is_none() && rule.lost_means_deleted(&p.m) {
                    if rule.forget_own {
                        gone.extend(p.file_path.take());
                        continue;
                    }
                    p.m.deleted = rule.mark("me");
                }
                out.push(p);
            }
        }
    }
    out.extend(fresh.into_values());
    out.sort_by(|a, b| a.m.ts_ms().cmp(&b.m.ts_ms()).then_with(|| a.m.key().cmp(&b.m.key())));
    (out, gone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(token: i64, ts: i64, kind: &str, text: &str) -> Item {
        let m = Message {
            time: "2026-08-01 10:00:00".into(),
            ts: json!(ts),
            chat_id: json!(10),
            kind: kind.into(),
            text: json!(text),
            token: json!(token),
            ..Default::default()
        };
        Item { m, status: None, file_path: None }
    }

    fn rule<'a>(period: &'a Period, since: Option<i64>) -> Rule<'a> {
        Rule { period, since, until: None, only_deleted: false, now: "2026-12-24 12:00:00", forget_own: false }
    }

    fn by_token(items: &[Item]) -> Vec<(i64, String, Option<String>)> {
        items
            .iter()
            .map(|it| {
                (
                    it.m.token.as_i64().unwrap(),
                    crate::base::json::plain(&it.m.text),
                    it.m.deleted.as_ref().map(|d| d.scope.clone()),
                )
            })
            .collect()
    }

    #[test]
    fn the_update_keeps_and_marks() {
        let mut period = Period::default();
        period.see(200);
        let before = vec![
            item(1, 100, "text", "older than the source"),
            item(2, 300, "text", "lost"),
            item(3, 400, "text", "erased"),
            item(4, 500, "text", "edited"),
            item(5, 550, "reaction", ""),
        ];
        let now = vec![item(3, 400, "deleted", ""), item(4, 500, "text", "edited now"), item(6, 600, "text", "new")];
        let (got, _) = combine(before, now, &rule(&period, None));
        assert_eq!(
            by_token(&got),
            vec![
                (1, "older than the source".into(), None),
                (2, "lost".into(), Some("me".into())),
                (3, "erased".into(), Some("everyone".into())),
                (4, "edited now".into(), None),
                (6, "new".into(), None),
            ]
        );
    }

    #[test]
    fn outside_this_run_nothing_is_marked() {
        let mut period = Period::default();
        period.see(100);
        let (got, _) = combine(vec![item(2, 300, "text", "x")], vec![], &rule(&period, Some(1000)));
        assert_eq!(by_token(&got), vec![(2, "x".into(), None)]);
        let only = Rule { only_deleted: true, ..rule(&period, None) };
        let (got, _) = combine(vec![item(2, 300, "text", "x")], vec![], &only);
        assert_eq!(by_token(&got), vec![(2, "x".into(), None)], "--deleted reads a part of the source");
    }

    #[test]
    fn records_come_back_from_json() {
        let mut it = item(7, 700, "photo", "look");
        it.m.sender_id = Some(2);
        it.m.deleted = Some(Deletion { noticed: "2026-12-01 10:00:00".into(), scope: "me".into() });
        it.status = Some("file");
        it.file_path = Some("10/files/2026-08/x.jpg".into());
        let mut rec = it.m.json();
        rec.insert("file_path".into(), json!("10/files/2026-08/x.jpg"));
        rec.insert("status".into(), json!("file"));
        let back = item_of(&rec);
        assert_eq!(back.m, it.m);
        assert_eq!((back.status, back.file_path), (it.status, it.file_path));
    }
}
