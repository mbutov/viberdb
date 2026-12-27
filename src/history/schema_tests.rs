//! The same history in both layouts: Viber 27.x (Events + Messages, reactions as Events.Type 3)
//! and Viber 29.x (message fields in Events, reactions in Reactions).
use super::*;
use crate::base::json::field;
use serde_json::{Map, json};

const T0: i64 = 1765000000000;

/// (event id, minute, direction, chat, contact, token, message type, body, info)
type Row = (i64, i64, i64, i64, i64, i64, i64, &'static str, Option<Value>);

fn rows() -> Vec<Row> {
    vec![
        (1, 0, 0, 10, 2, 101, 1, "hi", None),
        (2, 1, 1, 10, 1, 102, 1, "hello", Some(json!({"quote": {"token": 101, "text": "hi"}}))),
        (3, 2, 0, 10, 2, 103, 10, "", Some(json!({"Name": "Bob", "PhoneNumber": "+375000000003"}))),
        (4, 3, 0, 10, 2, 104, 9, "", Some(json!({"URL": "https://example.org"}))),
        (5, 4, 0, 10, 2, 105, 66, "gone", None),
        (6, 5, 0, 10, 2, 106, 99, "", None),
        (7, 6, 0, 20, 3, 107, 1, "family news", None),
        (8, 7, 0, 30, 4, 108, 1, "yo", None),
        // an edit of message 2: the original already shows the new text, so the edit is left out
        (9, 10, 1, 10, 1, 109, 1, "hello!", Some(json!({"edit": {"token": 102}}))),
        // an edit of a message that is not in the history: kept, it is all there is
        (10, 11, 0, 30, 4, 110, 1, "yo!", Some(json!({"edit": {"token": 999}}))),
        // a message deleted for everyone
        (11, 12, 0, 30, 4, 111, 72, "", None),
    ]
}

/// (reaction id, minute, chat, contact, token, token of the liked message)
const REACTIONS: [(i64, i64, i64, i64, i64, i64); 2] = [(51, 8, 10, 2, 201, 102), (52, 9, 20, 1, 202, 107)];

const COMMON: &str = "
    create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
    create table ChatRelation(ChatID INT, ContactID INT);
    create table ChatInfo(ChatID INT, Name TEXT, Flags INT);
    insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002'),
                               (3, '', 'Bobby', '+375000000003'), (4, '', '', '+375000000004');
    insert into ChatRelation values (10, 1), (10, 2), (20, 1), (20, 2), (20, 3), (30, 1), (30, 4),
                                    (40, 1), (40, 2), (50, 1), (50, 3);
    insert into ChatRelation values (60, 1), (60, 3);
    insert into ChatInfo values (10, '', 0), (20, 'Family', 4), (30, '', 0), (40, 'Family trip', 4), (50, '', 0),
                                (60, '', 4);";

fn layout_27(path: &Path) {
    let con = Connection::open(path).unwrap();
    con.execute_batch(COMMON).unwrap();
    con.execute_batch(
        "create table Events(EventID INT, TimeStamp INT, Direction INT, Type INT, ChatID INT, ContactID INT, Token INT);
         create table Messages(EventID INT, Type INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);",
    )
    .unwrap();
    for (id, min, dir, chat, contact, token, mtype, body, info) in rows() {
        con.execute(
            "insert into Events values (?, ?, ?, 0, ?, ?, ?)",
            rusqlite::params![id, T0 + min * 60000, dir, chat, contact, token],
        )
        .unwrap();
        con.execute(
            "insert into Messages values (?, ?, ?, ?, '', '')",
            rusqlite::params![id, mtype, body, info.map(|v| v.to_string())],
        )
        .unwrap();
    }
    for (id, min, chat, contact, token, liked) in REACTIONS {
        let dir = i64::from(contact == 1);
        con.execute(
            "insert into Events values (?, ?, ?, 3, ?, ?, ?)",
            rusqlite::params![id, T0 + min * 60000, dir, chat, contact, token],
        )
        .unwrap();
        con.execute("insert into Messages values (?, null, ?, null, '', '')", rusqlite::params![id, liked.to_string()])
            .unwrap();
    }
}

fn layout_29(path: &Path) {
    let con = Connection::open(path).unwrap();
    con.execute_batch(COMMON).unwrap();
    con.execute_batch(
        "create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                             MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
         create table Reactions(ReactionID INT, TimeStamp INT, ChatID INT, ContactID INT, Token INT, MessageToken INT);",
    )
    .unwrap();
    for (id, min, dir, chat, contact, token, mtype, body, info) in rows() {
        con.execute(
            "insert into Events values (?, ?, ?, ?, ?, ?, ?, ?, ?, '', '')",
            rusqlite::params![
                id,
                T0 + min * 60000,
                dir,
                chat,
                contact,
                token,
                mtype,
                body,
                info.map(|v| v.to_string())
            ],
        )
        .unwrap();
    }
    for (id, min, chat, contact, token, liked) in REACTIONS {
        con.execute(
            "insert into Reactions values (?, ?, ?, ?, ?, ?)",
            rusqlite::params![id, T0 + min * 60000, chat, contact, token, liked],
        )
        .unwrap();
    }
}

/// Runs `check` on the history in both layouts.
fn both(check: impl Fn(&Data, &str)) {
    for (name, make) in [("27.x", layout_27 as fn(&Path)), ("29.x", layout_29)] {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make(&db);
        check(&Data::open(&db, Some("375000000001")).unwrap(), name);
    }
}

fn messages(data: &Data, chat: i64, reactions: bool) -> Vec<Map<String, Value>> {
    let mut out = Vec::new();
    data.messages(&Query { chat_ids: Some(&[chat]), reactions, ..Default::default() }, |m| {
        out.push(m.json());
        Ok(())
    })
    .unwrap();
    out
}

#[test]
fn chats_names_kinds_counts() {
    both(|data, layout| {
        let chats = data.chats().unwrap();
        let get = |id: i64| chats.iter().find(|c| c.id == id).unwrap();
        assert_eq!((get(10).name.as_str(), get(10).kind, get(10).messages), ("Alice", "direct", 6), "{layout}");
        assert_eq!((get(20).name.as_str(), get(20).kind, get(20).members), ("Family", "group", 3), "{layout}");
        // no name, not in the address book: the phone only with --phones (spec 005 FR-019)
        assert_eq!((get(30).name.as_str(), get(30).kind), ("contact 4", "direct"), "{layout}");
        assert_eq!((get(50).name.as_str(), get(50).messages, get(50).last.as_str()), ("Bobby", 0, ""), "{layout}");
        let order: Vec<i64> = chats.iter().map(|c| c.id).take(3).collect();
        assert_eq!(order, [30, 20, 10], "{layout}: newest first");
        assert_eq!(get(20).phones, ["+375000000002", "+375000000003"], "{layout}");
        // a group without a name where only one other member is left: the flag says group
        assert_eq!((get(60).kind, get(60).name.as_str()), ("group", "Bobby"), "{layout}");
        assert_eq!(get(50).kind, "direct", "{layout}: the same members without the flag");
    });
}

#[test]
fn message_types_and_fields() {
    both(|data, layout| {
        let m = messages(data, 10, false);
        let kinds: Vec<&str> = m.iter().map(|m| field(m, "type")).collect();
        assert_eq!(kinds, ["text", "text", "contact", "link", "service", "type99"], "{layout}");
        let texts: Vec<&str> = m.iter().map(|m| field(m, "text")).collect();
        assert_eq!(texts, ["hi", "hello", "Bob +375000000003", "https://example.org", "", ""], "{layout}");
        assert_eq!((field(&m[0], "sender"), field(&m[0], "sender_phone")), ("Alice", "+375000000002"), "{layout}");
        assert_eq!((m[1]["outgoing"].clone(), field(&m[1], "sender")), (json!(true), "me"), "{layout}");
        assert_eq!((m[1]["reply_to"].clone(), field(&m[1], "reply_text")), (json!(101), "hi"), "{layout}");
        assert_eq!(m[0]["reply_to"], Value::Null, "{layout}");
        assert_eq!(field(&messages(data, 20, false)[0], "sender"), "Bobby", "{layout}: ClientName");
    });
}

#[test]
fn following_the_history() {
    both(|data, layout| {
        let after = |c: Cursor, chats: Option<&[i64]>| -> Vec<(Cursor, Map<String, Value>)> {
            data.after(c, chats, true).unwrap().into_iter().map(|(c, m)| (c, m.json())).collect()
        };
        let all = after(Cursor::default(), None);
        assert_eq!(all.len(), 13, "{layout}: 11 events (with the edits) and 2 reactions");
        assert_eq!(all.last().unwrap().0, data.cursor().unwrap(), "{layout}: the last cursor is the end");
        // from the cursor of any item: exactly the items after it
        for (k, (c, _)) in all.iter().enumerate() {
            assert_eq!(after(*c, None).len(), all.len() - k - 1, "{layout}: after item {k}");
        }
        let edit = all.iter().find(|(_, m)| m.contains_key("edit_of")).unwrap();
        assert_eq!((field(&edit.1, "text"), edit.1["edit_of"].clone()), ("hello!", json!(102)), "{layout}");
        let kinds: Vec<&str> = all.iter().map(|(_, m)| field(m, "type")).collect();
        assert_eq!(kinds.iter().filter(|k| **k == "reaction").count(), 2, "{layout}");
        let family = after(Cursor::default(), Some(&[20]));
        assert!(family.iter().all(|(_, m)| m["chat_id"] == json!(20)), "{layout}");
        assert_eq!(family.len(), 2, "{layout}: a message and a reaction");
        assert!(data.after(Cursor::default(), None, false).unwrap().iter().all(|(_, m)| m.kind != "reaction"));
    });
}

#[test]
fn deletions_are_noticed() {
    // the rows of every page: as if every page of the database changed (deletions.rs takes them from
    // the pages a sync replaces)
    for (name, make) in [("27.x", layout_27 as fn(&Path)), ("29.x", layout_29)] {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make(&db);
        let con = Connection::open(&db).unwrap();
        let rowids: std::collections::BTreeSet<i64> = con
            .prepare("select rowid from Events")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        let before = crate::store::deletions::before(&db, &rowids).unwrap();
        assert_eq!(before.len(), 11, "{name}: the messages, not the reactions");
        let table = if name == "27.x" { "Messages" } else { "Events" };
        let code = if name == "27.x" { "Type" } else { "MessageType" };
        con.execute(&format!("update {table} set {code} = 72, Body = null where EventID = 8"), []).unwrap();
        con.execute(&format!("delete from {table} where EventID in (7, 10)"), []).unwrap();
        con.execute("delete from Events where EventID in (7, 10)", []).unwrap();
        drop(con);
        let gone = crate::store::deletions::after(&db, &before).unwrap();
        let got: Vec<(i64, &str, Value)> = gone.iter().map(|g| (g.chat_id, g.kind, g.token.clone())).collect();
        // 10 is an edit: its row going away is no deletion; 11 was deleted for everyone before
        assert_eq!(got, [(20, "me", json!(107)), (30, "everyone", json!(108))], "{name}");
        assert_eq!(gone[0].event_id, 7, "{name}");
        assert!(
            crate::store::deletions::after(&db, &crate::store::deletions::before(&db, &rowids).unwrap())
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn edits_and_deletions() {
    both(|data, layout| {
        let m = messages(data, 10, false);
        let edits: Vec<(&str, bool)> =
            m.iter().filter(|m| m["edited"] == json!(true)).map(|m| (field(m, "text"), true)).collect();
        assert_eq!(edits, [("hello", true)], "{layout}: the original is marked");
        assert!(m.iter().all(|m| field(m, "text") != "hello!"), "{layout}: the edit event is left out");
        let chat30 = messages(data, 30, false);
        let other: Vec<(&str, &str)> = chat30.iter().map(|m| (field(m, "type"), field(m, "text"))).collect();
        assert_eq!(other, [("text", "yo"), ("text", "yo!"), ("deleted", "")], "{layout}");
    });
}

#[test]
fn reactions_only_when_asked() {
    both(|data, layout| {
        let plain = messages(data, 10, false);
        assert!(plain.iter().all(|m| field(m, "type") != "reaction"), "{layout}");
        let with = messages(data, 10, true);
        let r = with.last().unwrap();
        assert_eq!(
            (field(r, "type"), field(r, "text"), field(r, "sender")),
            ("reaction", "reaction to message 102", "Alice"),
            "{layout}"
        );
        assert_eq!(r["outgoing"], json!(false), "{layout}");
        let own = messages(data, 20, true);
        let r = own.last().unwrap();
        assert_eq!(
            (field(r, "type"), field(r, "sender"), r["outgoing"].clone()),
            ("reaction", "me", json!(true)),
            "{layout}"
        );
    });
}

#[test]
fn chat_by_id_name_phone_or_part() {
    both(|data, layout| {
        let id = |spec: &str| data.resolve_chat(spec).map(|c| c.id).map_err(|e| e.to_string());
        assert_eq!(id("10"), Ok(10), "{layout}");
        assert_eq!(id("family"), Ok(20), "{layout}: exact name wins over a longer one");
        assert_eq!(id("trip"), Ok(40), "{layout}");
        assert_eq!(id("+375 00 000 0004"), Ok(30), "{layout}: phone of a direct chat");
        let many = id("fam").unwrap_err();
        assert!(many.starts_with("2 chats match 'fam', use the id:"), "{layout}: {many}");
        assert!(id("nobody").unwrap_err().starts_with("no chat matches"), "{layout}");
    });
}

#[test]
fn an_id_may_be_negative() {
    // a backup copy numbers what the profile lacks below zero (002 research R4)
    let id = super::chats::spec_id;
    assert_eq!((id("72"), id("-72"), id("0")), (Some(72), Some(-72), Some(0)));
    assert_eq!((id("-"), id("--5"), id("-7a"), id("123456789"), id("")), (None, None, None, None, None));
}
