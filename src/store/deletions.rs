//! How a sync of the cache notices deleted messages (spec 013, research R1, R2, R6), whoever runs it.
//!
//! Viber deletes a message for oneself by removing its row from Events (27.x: and from Messages), and for
//! everyone by turning it into code 72 (29.x Events.MessageType, 27.x Messages.Type). Either way a leaf
//! page of the table that held the row changes. So a sync takes the row ids of the cells on the old
//! versions of the pages it is about to replace (and of the pages cut off or put on the free list, which
//! SQLite does not rewrite), reads those rows from the old cache, and after writing compares them with the
//! new cache. Row ids of other tables come along; they are harmless: those Events rows did not change.
//!
//! A rebuilt cache is compared with the old one as a whole, by EventID, without holding either in memory.
//!
//! The same comparison notices a call record (29.x, code 80) that Viber changed after the call (its outcome
//! and duration): `watch` and `events` report it as `edited` (013 FR-012, 009 User Story 4).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::base::error::Result;
use crate::store::journal::Gone;
use crate::store::see::Layout;

/// Code of a message deleted for everyone.
const DELETED_FOR_EVERYONE: i64 = 72;
/// Code of a call record (29.x).
const CALL: i64 = 80;
/// Code of a pin: Viber keeps pins when it cleans communities.
const PIN: i64 = 15;
/// Viber 29.x keeps this many of the last events of a community (002 Assumptions).
const COMMUNITY_KEEPS: i64 = 100;
/// Ids per `in (...)` list.
const CHUNK: usize = 500;
/// SQLite page type of a table leaf.
const TABLE_LEAF: u8 = 13;

/// What is compared of a message.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: i64,
    pub code: i64,
    pub chat_id: i64,
    pub token: Value,
    pub ts: i64,
    /// an edit event (Info.edit): not a message of its own
    pub edit: bool,
    /// a call record: what Viber may change after the call (Info, Duration, Body)
    pub call: Option<String>,
}

// --- pages ---------------------------------------------------------------------------------------------

/// A big-endian SQLite varint at `at`: the value and its length.
fn varint(b: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut v: u64 = 0;
    for i in 0..9 {
        let byte = *b.get(at + i)?;
        if i == 8 {
            return Some(((v << 8) | u64::from(byte), 9));
        }
        v = (v << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

fn be16(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?])))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?]))
}

/// The row ids of the cells of a table leaf page; nothing for other pages (or garbage).
pub fn leaf_rowids(page: &[u8], pgno: u32, usable: usize, out: &mut BTreeSet<i64>) {
    let head = if pgno == 1 { 100 } else { 0 };
    let usable = usable.min(page.len());
    if page.get(head) != Some(&TABLE_LEAF) {
        return;
    }
    let Some(cells) = be16(page, head + 3) else { return };
    for i in 0..cells {
        let Some(at) = be16(page, head + 8 + 2 * i) else { return };
        if at < head + 8 || at >= usable {
            continue;
        }
        let Some((_, n)) = varint(&page[..usable], at) else { continue };
        if let Some((rowid, _)) = varint(&page[..usable], at + n) {
            out.insert(rowid.cast_signed());
        }
    }
}

/// The free-list trunk page: the next trunk and the leaf pages it lists.
fn trunk(page: &[u8], usable: usize) -> (u32, Vec<u32>) {
    let next = be32(page, 0).unwrap_or(0);
    let n = be32(page, 4).unwrap_or(0) as usize;
    let n = n.min(usable / 4 - 2);
    (next, (0..n).filter_map(|i| be32(page, 8 + 4 * i)).collect())
}

/// The row ids of table leaf cells on the old versions (`old`, the cache before the sync) of the pages a
/// sync changes, cuts, or puts on the free list without rewriting them.
pub fn candidates(
    old: &File,
    layout: Layout,
    old_pages: u32,
    new_pages: u32,
    changes: &[(u32, Vec<u8>)],
) -> io::Result<BTreeSet<i64>> {
    let usable = layout.page_size - layout.reserve;
    let changed: HashMap<u32, &[u8]> = changes.iter().map(|(p, page)| (*p, page.as_slice())).collect();
    let mut buf = vec![0u8; layout.page_size];
    let mut old_page = |pgno: u32, out: &mut BTreeSet<i64>| -> io::Result<()> {
        if pgno >= 1 && pgno <= old_pages {
            crate::store::io::read_at(old, &mut buf, u64::from(pgno - 1) * layout.page_size as u64)?;
            leaf_rowids(&buf, pgno, usable, out);
        }
        Ok(())
    };
    let mut out = BTreeSet::new();
    let mut looked = HashSet::new();
    for &pgno in changed.keys().chain(&(new_pages + 1..=old_pages).collect::<Vec<_>>()) {
        if looked.insert(pgno) {
            old_page(pgno, &mut out)?;
        }
    }
    // the free list of the new version: the leaves listed by trunk pages that changed were freed now
    let mut new_page = vec![0u8; layout.page_size];
    let mut read_new = |pgno: u32| -> io::Result<Vec<u8>> {
        match changed.get(&pgno) {
            Some(p) => Ok(p.to_vec()),
            // unchanged: as in the old cache; a page past its end that did not change has no data
            None if pgno <= old_pages => {
                crate::store::io::read_at(old, &mut new_page, u64::from(pgno - 1) * layout.page_size as u64)?;
                Ok(new_page.clone())
            }
            None => Ok(vec![0u8; layout.page_size]),
        }
    };
    let mut next = be32(&read_new(1)?, 32).unwrap_or(0);
    let mut trunks = 0;
    while next != 0 && next <= new_pages && trunks < new_pages {
        trunks += 1;
        let page = read_new(next)?;
        let (after, leaves) = trunk(&page, usable);
        if changed.contains_key(&next) {
            for leaf in leaves {
                if looked.insert(leaf) {
                    old_page(leaf, &mut out)?;
                }
            }
        }
        next = after;
    }
    Ok(out)
}

// --- rows ----------------------------------------------------------------------------------------------

/// The layouts of Viber's tables, as far as deletions go.
struct Schema {
    /// 29.x: message fields in Events
    merged: bool,
    has_events: bool,
    has_messages: bool,
    /// 29.x: Events.Duration (of calls)
    has_duration: bool,
}

impl Schema {
    fn of(con: &Connection) -> Result<Schema> {
        let columns = |table: &str| -> Result<Vec<String>> {
            let mut st = con.prepare(&format!("pragma table_info({table})"))?;
            Ok(st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<_>>()?)
        };
        let events = columns("Events")?;
        Ok(Schema {
            merged: events.iter().any(|c| c == "MessageType"),
            has_events: !events.is_empty(),
            has_messages: !columns("Messages")?.is_empty(),
            has_duration: events.iter().any(|c| c == "Duration"),
        })
    }

    /// The message rows, `where` added to their filter, in EventID order.
    fn rows_sql(&self, filter: &str) -> String {
        let edit = |info: &str| {
            format!(
                "coalesce({info} like '%\"edit\"%' and json_valid({info}) \
                 and json_extract({info}, '$.edit.token') is not null, 0)"
            )
        };
        if self.merged {
            let duration = if self.has_duration { "e.Duration" } else { "''" };
            format!(
                "select e.EventID id, coalesce(e.MessageType, 0) code, e.ChatID chat, e.Token token, \
                 e.TimeStamp ts, {} edit, case when e.MessageType = {CALL} then coalesce(e.Info, '') || '|' || \
                 coalesce({duration}, '') || '|' || coalesce(e.Body, '') end call \
                 from Events e where 1{filter} order by e.EventID",
                edit("e.Info")
            )
        } else {
            let (code, info, join) = if self.has_messages {
                ("m.Type", edit("m.Info"), "left join Messages m on m.EventID = e.EventID")
            } else {
                ("0", "0".to_string(), "")
            };
            format!(
                "select e.EventID id, coalesce({code}, 0) code, e.ChatID chat, e.Token token, e.TimeStamp ts, \
                 {info} edit, null call from Events e {join} where e.Type = {}{filter} order by e.EventID",
                crate::history::EVENT_MESSAGE
            )
        }
    }
}

fn row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Row> {
    let int =
        |i: usize| -> rusqlite::Result<i64> { Ok(crate::base::sqlite::json(r.get_ref(i)?).as_i64().unwrap_or(0)) };
    Ok(Row {
        id: int(0)?,
        code: int(1)?,
        chat_id: int(2)?,
        token: crate::base::sqlite::json(r.get_ref(3)?),
        ts: int(4)?,
        edit: int(5)? != 0,
        call: r.get(6)?,
    })
}

fn open(path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?)
}

fn list(ids: &[i64]) -> String {
    ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
}

/// The message rows with these EventIDs, in EventID order.
fn rows_by_id(con: &Connection, schema: &Schema, ids: &BTreeSet<i64>) -> Result<Vec<Row>> {
    let mut out = Vec::new();
    let ids: Vec<i64> = ids.iter().copied().collect();
    for chunk in ids.chunks(CHUNK) {
        let mut st = con.prepare(&schema.rows_sql(&format!(" and e.EventID in ({})", list(chunk))))?;
        out.extend(st.query_map([], row)?.collect::<rusqlite::Result<Vec<_>>>()?);
    }
    Ok(out)
}

/// Before a sync writes: the message rows of the old cache whose row (27.x: or Messages row) has one of
/// these row ids.
pub fn before(cache: &Path, rowids: &BTreeSet<i64>) -> Result<Vec<Row>> {
    let con = open(cache)?;
    let schema = Schema::of(&con)?;
    if !schema.has_events || rowids.is_empty() {
        return Ok(Vec::new());
    }
    let rowids: Vec<i64> = rowids.iter().copied().collect();
    let mut ids = BTreeSet::new();
    let tables: &[&str] = if schema.has_messages && !schema.merged { &["Events", "Messages"] } else { &["Events"] };
    for table in tables {
        for chunk in rowids.chunks(CHUNK) {
            let mut st = con.prepare(&format!("select EventID from {table} where rowid in ({})", list(chunk)))?;
            for id in st.query_map([], |r| r.get_ref(0).map(crate::base::sqlite::json))? {
                if let Some(id) = id?.as_i64() {
                    ids.insert(id);
                }
            }
        }
    }
    rows_by_id(&con, &schema, &ids)
}

/// After a sync wrote: what happened to the rows `before` took, communities cleaned by Viber left out.
pub fn after(cache: &Path, before: &[Row]) -> Result<Vec<Gone>> {
    if before.is_empty() {
        return Ok(Vec::new());
    }
    let con = open(cache)?;
    let schema = Schema::of(&con)?;
    if !schema.has_events {
        return Ok(Vec::new());
    }
    let ids: BTreeSet<i64> = before.iter().map(|r| r.id).collect();
    let now = rows_by_id(&con, &schema, &ids)?;
    let gone = diff(before.iter().cloned().map(Ok), now.into_iter().map(Ok))?;
    without_cleanup(&con, &schema, gone)
}

/// A rebuilt cache (`new`, not yet in place) against the old one, every message.
pub fn compare(old: &Path, new: &Path) -> Result<Vec<Gone>> {
    let (a, b) = (open(old)?, open(new)?);
    let (sa, sb) = (Schema::of(&a)?, Schema::of(&b)?);
    if !sa.has_events || !sb.has_events {
        return Ok(Vec::new());
    }
    let mut qa = a.prepare(&sa.rows_sql(""))?;
    let mut qb = b.prepare(&sb.rows_sql(""))?;
    let rows_a = qa.query_map([], row)?.map(|r| r.map_err(Into::into));
    let rows_b = qb.query_map([], row)?.map(|r| r.map_err(Into::into));
    let gone = diff(rows_a, rows_b)?;
    without_cleanup(&b, &sb, gone)
}

/// Both sides in EventID order: a message that was there and is gone (or has another token now) was deleted
/// for oneself; one that turned into code 72 was deleted for everyone; a call record that changed is a
/// `call`. Edit events are not messages. Each comes with the time of the message.
fn diff(
    before: impl Iterator<Item = Result<Row>>,
    after: impl Iterator<Item = Result<Row>>,
) -> Result<Vec<(i64, Gone)>> {
    let mut after = after.peekable();
    let mut out = Vec::new();
    for b in before {
        let b = b?;
        let mut now = None;
        loop {
            let a_id = match after.peek() {
                None => break,
                Some(Ok(a)) => a.id,
                Some(Err(_)) => match after.next() {
                    Some(Err(e)) => return Err(e),
                    _ => break,
                },
            };
            if a_id < b.id {
                after.next();
                continue;
            }
            if a_id == b.id {
                now = after.next().transpose()?;
            }
            break;
        }
        if b.edit || b.code == DELETED_FOR_EVERYONE {
            continue;
        }
        let kind = match now {
            Some(a) if a.token == b.token && a.code == DELETED_FOR_EVERYONE => "everyone",
            Some(a) if a.token == b.token && a.call.is_some() && b.call.is_some() && a.call != b.call => "call",
            Some(a) if a.token == b.token => continue,
            _ => "me",
        };
        out.push((b.ts, Gone { kind, chat_id: b.chat_id, token: b.token, event_id: b.id }));
    }
    Ok(out)
}

/// Viber 29.x keeps the last 100 events of a community and deletes the older ones at every start (002
/// FR-033): a message gone for oneself is no deletion when its chat is a group that still has at least 100
/// messages (pins not counted) and it is older than the oldest of them.
fn without_cleanup(con: &Connection, schema: &Schema, gone: Vec<(i64, Gone)>) -> Result<Vec<Gone>> {
    let mut oldest: HashMap<i64, Option<(i64, i64)>> = HashMap::new();
    let mut out = Vec::with_capacity(gone.len());
    for (ts, g) in gone {
        if g.kind == "me" {
            let kept = match oldest.get(&g.chat_id) {
                Some(k) => *k,
                None => {
                    let k = community_oldest(con, schema, g.chat_id)?;
                    oldest.insert(g.chat_id, k);
                    k
                }
            };
            if kept.is_some_and(|k| (ts, g.event_id) < k) {
                continue;
            }
        }
        out.push(g);
    }
    Ok(out)
}

/// For a group with at least COMMUNITY_KEEPS messages that are not pins: the oldest of them (time, id).
fn community_oldest(con: &Connection, schema: &Schema, chat: i64) -> Result<Option<(i64, i64)>> {
    let columns = {
        let mut st = con.prepare("pragma table_info(ChatInfo)")?;
        st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()?
    };
    if columns.is_empty() {
        return Ok(None);
    }
    let flags = if columns.iter().any(|c| c == "Flags") { "Flags" } else { "0" };
    let info: Option<(String, i64)> = con
        .query_row(&format!("select Name, coalesce({flags}, 0) from ChatInfo where ChatID = ?1"), [chat], |r| {
            Ok((crate::base::sqlite::text(r.get_ref(0)?), r.get(1)?))
        })
        .map(Some)
        .or_else(|e| if e == rusqlite::Error::QueryReturnedNoRows { Ok(None) } else { Err(e) })?;
    let members: i64 =
        con.query_row("select count(*) from ChatRelation where ChatID = ?1", [chat], |r| r.get(0)).unwrap_or(0);
    // as `chats` tells a group: the flag, a name, or more than two members
    let group =
        info.is_some_and(|(name, flags)| flags & 4 != 0 || !crate::base::json::clean(&name).is_empty()) || members > 2;
    if !group {
        return Ok(None);
    }
    let kept = format!("({}) k where k.code <> {PIN}", schema.rows_sql(&format!(" and e.ChatID = {chat}")));
    let n: i64 = con.query_row(&format!("select count(*) from {kept}"), [], |r| r.get(0))?;
    if n < COMMUNITY_KEEPS {
        return Ok(None);
    }
    let first = con.query_row(&format!("select k.ts, k.id from {kept} order by k.ts, k.id limit 1"), [], |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
    })?;
    Ok(Some(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varints() {
        assert_eq!(varint(&[0x05], 0), Some((5, 1)));
        assert_eq!(varint(&[0x81, 0x00], 0), Some((128, 2)));
        assert_eq!(varint(&[0xff; 9], 0), Some((u64::MAX, 9)));
        assert_eq!(varint(&[0x81], 0), None, "cut short");
    }

    #[test]
    fn row_ids_of_the_leaf_pages() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("t.db");
        let con = Connection::open(&path).unwrap();
        con.execute_batch(
            "pragma page_size = 1024; create table t(id integer primary key, v text);
             with recursive n(i) as (select 1 union all select i + 1 from n where i < 500)
             insert into t select i * 1000003, printf('%050d', i) from n;
             insert into t values (1099511627776, 'big'), (-5, 'negative');
             create index t_v on t(v);",
        )
        .unwrap();
        let want: BTreeSet<i64> = con
            .prepare("select rowid from t")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        drop(con);
        let bytes = std::fs::read(&path).unwrap();
        let mut got = BTreeSet::new();
        for (i, page) in bytes.chunks(1024).enumerate() {
            leaf_rowids(page, i as u32 + 1, 1024, &mut got);
        }
        // page 1 is the leaf of sqlite_master (rows 1 and 2: the table and the index); index pages give nothing
        got.remove(&1);
        got.remove(&2);
        assert_eq!(got, want);
        let mut none = BTreeSet::new();
        leaf_rowids(&[0u8; 1024], 3, 1024, &mut none);
        leaf_rowids(&[13, 0, 0, 255, 255, 0, 0, 0, 0xff, 0xff], 3, 1024, &mut none);
        assert!(none.is_empty(), "garbage gives nothing");
    }
}
