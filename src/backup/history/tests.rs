use super::*;
use crate::base::json::field;
use crate::history::{Data, Query};
use crate::viber::codes::{CALL, COMMUNITY, DELETED_FOR_EVERYONE, PIN};
use serde_json::{Map, Value};

pub(super) const T0: i64 = 1_765_000_000_000;
pub(super) const MIN: i64 = 60_000;
pub(super) const NOW: i64 = 1_766_000_000_000;

/// A message: id, minute, direction, chat, contact, token, code, body.
pub(super) type Row = (i64, i64, i64, i64, i64, i64, i64, &'static str);

/// A history: contacts (id, name, number, mid), chats (id, name, token, flags, PGType), members,
/// messages (id, minute, direction, chat, contact, token, code, body), reactions (id, minute, chat,
/// contact, token, liked token).
#[derive(Clone, Default)]
pub(super) struct Hist {
    pub(super) contacts: Vec<(i64, &'static str, &'static str, &'static str)>,
    pub(super) chats: Vec<(i64, &'static str, i64, i64, i64)>,
    pub(super) members: Vec<(i64, i64)>,
    pub(super) messages: Vec<Row>,
    pub(super) reactions: Vec<(i64, i64, i64, i64, i64, i64)>,
}

#[allow(clippy::too_many_lines, reason = "one scenario checked step by step")]
pub(super) fn make(path: &Path, split: bool, h: &Hist) {
    let con = Connection::open(path).unwrap();
    con.execute_batch(
        "create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT);
         create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
         create table ChatRelation(ChatID INTEGER, ContactID INTEGER);
         create table Versions(VersionNumber TEXT, TimeStamp INT);
         create table Settings(Title TEXT, Value TEXT);
         create table DownloadFile(DownloadID varchar(100) not null, EventID integer, Type small int not null,
                                   DownloadStatus small int not null, primary key(DownloadID, EventID, Type));
         create table EventsMetaData(EventID integer not null, Type integer not null, Value varchar not null,
                                     primary key(EventID, Type));
         create table ChatsMetaData(ChatToken varchar(50) not null, Type integer not null, Value varchar not null,
                                    primary key(ChatToken, Type));
         create table ContactMetaData(ContactToken TEXT, Type integer, Value varchar, primary key(ContactToken, Type));",
    )
    .unwrap();
    if split {
        con.execute_batch(
            "insert into Versions values ('69.0.0.0', 1);
             create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT, Type INT,
                                 ChatID INT, ContactID INT, Token INT);
             create table Messages(EventID INTEGER PRIMARY KEY, Type INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                                   ThumbnailPath TEXT);
             create table Calls(EventID INTEGER PRIMARY KEY, Type INTEGER, Duration INTEGER, Status INTEGER);
             create table LikeRelation(MessageToken INTEGER NOT NULL, LikeEventID INTEGER NOT NULL,
                                       primary key(MessageToken, LikeEventID));
             create trigger remove_event after delete on Events begin
                 delete from Messages where EventID = old.EventID; end;",
        )
        .unwrap();
    } else {
        con.execute_batch(
            "insert into Versions values ('83.0.0.0', 1);
             create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT, ChatID INT,
                                 ContactID INT, Token INT, MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                                 ThumbnailPath TEXT);
             create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, ChatID INT,
                                    ContactID INT, Token INT, MessageToken INT, ReactionType TEXT,
                                    UNIQUE (ChatID, MessageToken, ContactID));",
        )
        .unwrap();
    }
    for (id, name, number, mid) in &h.contacts {
        con.execute("insert into Contact values (?1, ?2, '', ?3, ?4)", rusqlite::params![id, name, number, mid])
            .unwrap();
    }
    for (id, name, token, flags, pg) in &h.chats {
        let token = (*token != 0).then_some(*token);
        con.execute("insert into ChatInfo values (?1, ?2, ?3, ?4, ?5)", rusqlite::params![id, name, token, flags, pg])
            .unwrap();
    }
    for (chat, contact) in &h.members {
        con.execute("insert into ChatRelation values (?1, ?2)", [chat, contact]).unwrap();
    }
    for (id, min, dir, chat, contact, token, code, body) in &h.messages {
        let ts = T0 + min * MIN;
        let body = (code != &DELETED_FOR_EVERYONE).then_some(*body);
        if split && *code == CALL {
            // 27.x: a call is an event of type 1 with a row of Calls
            con.execute(
                "insert into Events values (?1, ?2, ?3, 1, ?4, ?5, ?6)",
                rusqlite::params![id, ts, dir, chat, contact, token],
            )
            .unwrap();
            con.execute("insert into Calls values (?1, 1, 0, 2)", [id]).unwrap();
        } else if split {
            con.execute(
                "insert into Events values (?1, ?2, ?3, 0, ?4, ?5, ?6)",
                rusqlite::params![id, ts, dir, chat, contact, token],
            )
            .unwrap();
            con.execute("insert into Messages values (?1, ?2, ?3, null, '', '')", rusqlite::params![id, code, body])
                .unwrap();
        } else {
            con.execute(
                "insert into Events values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, null, '', '')",
                rusqlite::params![id, ts, dir, chat, contact, token, code, body],
            )
            .unwrap();
        }
    }
    make_sides(&con, h);
    for (id, min, chat, contact, token, liked) in &h.reactions {
        let ts = T0 + min * MIN;
        if split {
            con.execute(
                "insert into Events values (?1, ?2, 0, 3, ?3, ?4, ?5)",
                rusqlite::params![id, ts, chat, contact, token],
            )
            .unwrap();
            con.execute(
                "insert into Messages values (?1, null, ?2, null, '', '')",
                rusqlite::params![id, liked.to_string()],
            )
            .unwrap();
            con.execute("insert into LikeRelation values (?1, ?2)", [liked, id]).unwrap();
        } else {
            con.execute(
                "insert into Reactions values (?1, ?2, ?3, ?4, ?5, ?6, '1')",
                rusqlite::params![id, ts, chat, contact, token, liked],
            )
            .unwrap();
        }
    }
}

/// What Viber keeps beside the messages, chats and contacts: each value names what it belongs to.
fn make_sides(con: &Connection, h: &Hist) {
    for (id, .., token, _, _) in &h.messages {
        con.execute("insert into DownloadFile values ('d' || ?2, ?1, 1, 4)", [id, token]).unwrap();
        con.execute("insert into EventsMetaData values (?1, 3, 'm' || ?2)", [id, token]).unwrap();
    }
    for (_, _, _, mid) in &h.contacts {
        con.execute("insert into ContactMetaData values (?1, 2, 'of ' || ?1)", [mid]).unwrap();
    }
    for (id, _, token, _, _) in &h.chats {
        let other = h.members.iter().find(|m| m.0 == *id && m.1 != 1).map(|m| m.1);
        let mid = h.contacts.iter().find(|c| Some(c.0) == other).map(|c| c.3);
        let key = if *token == 0 { mid.map(str::to_string) } else { Some(token.to_string()) };
        if let Some(key) = key {
            con.execute("insert into ChatsMetaData values (?1, 7, 'of ' || ?1)", [key]).unwrap();
        }
    }
}

/// The owner (1) and Alice (2) in a direct chat (10), Bob (3) with them in a group (20), a community
/// (30) with a pin and four posts.
pub(super) fn first() -> Hist {
    Hist {
        contacts: vec![
            (1, "Me", "+375000000001", "mid-me"),
            (2, "Alice", "+375000000002", "mid-alice"),
            (3, "Bob", "+375000000003", "mid-bob"),
            (4, "Carol", "+375000000004", "mid-carol"),
        ],
        chats: vec![(10, "", 0, 0, 255), (20, "Family", 7001, 4, 255), (30, "News", 7002, 4, COMMUNITY)],
        members: vec![(10, 1), (10, 2), (20, 1), (20, 2), (20, 3), (30, 1)],
        messages: vec![
            (1, 0, 0, 10, 2, 101, 1, "hi"),
            (2, 1, 1, 10, 1, 102, 1, "hello"),
            (3, 2, 0, 10, 2, 103, 1, "secret"),
            (4, 3, 0, 20, 3, 104, 1, "family news"),
            (5, 1, 0, 30, 4, 105, PIN, "pinned"),
            (6, 2, 0, 30, 4, 106, 1, "post 1"),
            (7, 3, 0, 30, 4, 107, 1, "post 2"),
            (8, 4, 0, 30, 4, 108, 1, "post 3"),
            (9, 5, 0, 30, 4, 109, 1, "post 4"),
        ],
        reactions: vec![(51, 6, 10, 2, 201, 102), (52, 7, 20, 2, 202, 104)],
    }
}

pub(super) struct Run {
    _dir: tempfile::TempDir,
    pub(super) history: PathBuf,
    built: Built,
}

use std::path::PathBuf;

/// Builds the history of `profile` with `previous` (a history built the same way) carried over.
pub(super) fn run(split: bool, previous: Option<&Path>, profile: &Hist) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let history = dir.path().join("history.db");
    make(&history, split, profile);
    let built = build(&history, previous, "375000000001", NOW).unwrap();
    Run { _dir: dir, history, built }
}

pub(super) fn records(path: &Path, chat: i64, reactions: bool) -> Vec<Map<String, Value>> {
    let data = Data::open(path, Some("375000000001")).unwrap();
    let mut out = Vec::new();
    data.messages(&Query { chat_ids: Some(&[chat]), reactions, ..Default::default() }, |m| {
        out.push(m.json());
        Ok(())
    })
    .unwrap();
    out
}

/// (text, deleted_for) of the messages of a chat.
fn texts(path: &Path, chat: i64) -> Vec<(String, String)> {
    records(path, chat, false)
        .iter()
        .map(|m| (field(m, "text").to_string(), field(m, "deleted_for").to_string()))
        .collect()
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
}

pub(super) fn both(check: impl Fn(bool, &str)) {
    for (split, name) in [(true, "27.x"), (false, "29.x")] {
        check(split, name);
    }
}

#[test]
fn the_first_history_is_the_profile() {
    both(|split, name| {
        let r = run(split, None, &first());
        assert_eq!((r.built.messages, r.built.new_messages, r.built.deleted), (9, 9, 0), "{name}");
        let con = Connection::open(&r.history).unwrap();
        assert_eq!(count(&con, "select count(*) from sqlite_master where type = 'trigger'").unwrap(), 0, "{name}");
        assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 0, "{name}: nothing noticed yet");
    });
}

#[test]
fn deleted_messages_stay_with_a_mark() {
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        // 103 deleted for me (gone), 102 deleted for everyone (code 72, text cleared), a new message
        later.messages.retain(|m| m.5 != 103);
        later.messages[1] = (2, 1, 1, 10, 1, 102, DELETED_FOR_EVERYONE, "");
        later.messages.push((10, 8, 0, 10, 2, 110, 1, "new"));
        let two = run(split, Some(&one.history), &later);
        assert_eq!((two.built.messages, two.built.new_messages, two.built.deleted), (10, 1, 2), "{name}");
        assert_eq!(
            texts(&two.history, 10),
            pairs(&[("hi", ""), ("hello", "everyone"), ("secret", "me"), ("new", "")]),
            "{name}"
        );
        let m = &records(&two.history, 10, false)[2];
        assert_eq!(m["deleted_in_viber"], serde_json::json!(crate::history::ts_local(&NOW.into())), "{name}");
        assert_eq!(field(&records(&two.history, 10, false)[0], "sender"), "Alice", "{name}");

        // the next run keeps the marks as they were; a message back in the profile loses its mark
        let mut back = later.clone();
        back.messages.push((3, 2, 0, 10, 2, 103, 1, "secret"));
        let dir = tempfile::tempdir().unwrap();
        let history = dir.path().join("h.db");
        make(&history, split, &back);
        build(&history, Some(&two.history), "375000000001", NOW + 1000).unwrap();
        assert_eq!(
            texts(&history, 10),
            pairs(&[("hi", ""), ("hello", "everyone"), ("secret", ""), ("new", "")]),
            "{name}"
        );
        let con = Connection::open(&history).unwrap();
        assert_eq!(
            count(&con, "select Noticed from ViberdbDeleted").unwrap(),
            NOW,
            "{name}: the first time it was noticed"
        );
    });
}

#[test]
fn a_call_deleted_in_viber_stays_with_a_mark() {
    both(|split, name| {
        let mut with_call = first();
        with_call.messages.push((11, 6, 0, 10, 2, 111, CALL, ""));
        let one = run(split, None, &with_call);
        assert_eq!(one.built.messages, 10, "{name}: the call is counted");
        let two = run(split, Some(&one.history), &first());
        assert_eq!((two.built.messages, two.built.deleted), (10, 1), "{name}");
        let calls: Vec<_> = records(&two.history, 10, false)
            .into_iter()
            .filter(|m| field(m, "type") == "call")
            .map(|m| field(&m, "deleted_for").to_string())
            .collect();
        assert_eq!(calls, vec!["me".to_string()], "{name}: the call is kept, marked");
    });
}

#[test]
fn a_profile_restored_in_part_keeps_the_older_history_unmarked() {
    both(|split, name| {
        let one = run(split, None, &first());
        // a new installation: other ids for everybody, only the messages from minute 2 on came back
        let fresh = Hist {
            contacts: vec![(1, "Me", "+375000000001", "mid-me"), (7, "Alice", "+375000000002", "mid-alice")],
            chats: vec![(5, "", 0, 0, 255)],
            members: vec![(5, 1), (5, 7)],
            messages: vec![(1, 2, 0, 5, 7, 103, 1, "secret"), (2, 9, 0, 5, 7, 111, 1, "after")],
            reactions: vec![],
        };
        let two = run(split, Some(&one.history), &fresh);
        assert_eq!(
            texts(&two.history, 5),
            pairs(&[("hi", ""), ("hello", ""), ("secret", ""), ("after", "")]),
            "{name}"
        );
        let senders: Vec<String> =
            records(&two.history, 5, false).iter().map(|m| field(m, "sender").to_string()).collect();
        assert_eq!(senders, ["Alice", "me", "Alice", "Alice"], "{name}");
        // within the period of the profile the chats that did not come back count as deleted (FR-024)
        assert_eq!(two.built.deleted, 5, "{name}");
        // the chats the profile lost stay, with their members and messages
        let data = Data::open(&two.history, Some("375000000001")).unwrap();
        let family = data.resolve_chat("Family").unwrap();
        assert_eq!((family.members, family.messages), (3, 1), "{name}");
        assert!(family.id < 0 || family.id == 20, "{name}: {}", family.id);
    });
}

#[test]
fn the_cleanup_of_a_community_is_not_a_deletion() {
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        // Viber kept the pin and the last posts: post 1 went with the cleanup, post 3 was deleted
        later.messages.retain(|m| ![106, 108].contains(&m.5));
        later.contacts.retain(|c| c.0 != 4);
        let two = run(split, Some(&one.history), &later);
        assert_eq!(
            texts(&two.history, 30),
            pairs(&[("pinned", ""), ("post 1", ""), ("post 2", ""), ("post 3", "me"), ("post 4", "")]),
            "{name}"
        );
        let data = Data::open(&two.history, Some("375000000001")).unwrap();
        assert!(data.contact(4).is_some_and(|c| c.name == "Carol"), "{name}: the contact stays");
    });
}

#[test]
fn a_profile_without_messages_marks_nothing() {
    both(|split, name| {
        let one = run(split, None, &first());
        let empty = Hist { messages: vec![], reactions: vec![], ..first() };
        let two = run(split, Some(&one.history), &empty);
        assert_eq!((two.built.messages, two.built.deleted), (9, 0), "{name}");
    });
}

#[test]
fn reactions_follow_the_profile_except_on_messages_it_lost() {
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        later.reactions.clear(); // both taken back...
        later.messages.retain(|m| m.5 != 102); // ...and the message of the first deleted
        let two = run(split, Some(&one.history), &later);
        let liked: Vec<String> = records(&two.history, 10, true)
            .iter()
            .filter(|m| field(m, "type") == "reaction")
            .map(|m| field(m, "text").to_string())
            .collect();
        assert_eq!(liked, ["reaction to message 102"], "{name}");
        assert!(records(&two.history, 20, true).iter().all(|m| field(m, "type") != "reaction"), "{name}");
    });
}

#[test]
fn the_journal_of_members() {
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        later.members.retain(|m| *m != (20, 3));
        later.members.push((20, 4));
        later.contacts.retain(|c| c.0 != 3);
        let two = run(split, Some(&one.history), &later);
        let con = Connection::open(&two.history).unwrap();
        let mut st =
            con.prepare("select ChatID, ContactID, Change, Noticed from ViberdbMembers order by Change").unwrap();
        let rows: Vec<(i64, i64, String, i64)> = st
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .map(|x| x.unwrap())
            .collect();
        assert_eq!(rows, [(20, 4, "joined".into(), NOW), (20, 3, "left".into(), NOW)], "{name}");
        let data = Data::open(&two.history, Some("375000000001")).unwrap();
        assert!(data.contact(3).is_some_and(|c| c.name == "Bob"), "{name}: who left stays");
        assert_eq!(data.resolve_chat("Family").unwrap().members, 3, "{name}: the members are the profile's");
        // the journal is carried over
        let three = run(split, Some(&two.history), &later);
        let con = Connection::open(&three.history).unwrap();
        assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 2, "{name}");
    });
}

#[test]
fn a_profile_older_than_the_copy_is_translated_up() {
    // the copy is in 83; the profile came back in 69 (an older Viber): the history stays in 83
    let one = run(false, None, &first());
    let mut older = first();
    older.messages.retain(|m| m.5 != 103);
    older.reactions.clear();
    let two = run(true, Some(&one.history), &older);
    assert_eq!((two.built.schema, two.built.messages, two.built.deleted), (Some(83), 9, 1));
    assert_eq!(texts(&two.history, 10), pairs(&[("hi", ""), ("hello", ""), ("secret", "me")]));
    let con = Connection::open(&two.history).unwrap();
    assert_eq!(count(&con, "select count(*) from ViberdbOrigin where Schema = 69").unwrap(), 8, "translated");
    assert_eq!(count(&con, "select count(*) from sqlite_master where name = 'Messages'").unwrap(), 0);
}

#[test]
fn schemas_of_the_same_tables_keep_the_newer() {
    let one = run(false, None, &first());
    Connection::open(&one.history).unwrap().execute_batch("insert into Versions values ('85.0.0.0', 2)").unwrap();
    let two = run(false, Some(&one.history), &first());
    assert_eq!(two.built.schema, Some(85), "83 after 85: the history stays in 85");
    assert!(meeting(Some(90), Some(83)).is_err());
    assert!(meeting(None, Some(83)).is_err());
    assert!(matches!(meeting(None, None), Ok(Meeting::Same)));
}

#[test]
fn the_same_profile_again_gives_the_same_history() {
    both(|split, name| {
        let one = run(split, None, &first());
        // a new installation: ids taken, chats and contacts lost, a message deleted for everyone
        let fresh = Hist {
            contacts: vec![(1, "Me", "+375000000001", "mid-me"), (2, "Dan", "+375000000009", "mid-dan")],
            chats: vec![(10, "", 0, 0, 255)],
            members: vec![(10, 1), (10, 2)],
            messages: vec![(1, 2, 0, 10, 2, 900, 1, "other"), (3, 3, 0, 10, 2, 901, DELETED_FOR_EVERYONE, "")],
            reactions: vec![],
        };
        let two = run(split, Some(&one.history), &fresh);
        let three = run(split, Some(&two.history), &fresh);
        assert_eq!((two.built.new_messages, three.built.new_messages), (2, 0), "{name}");
        assert_eq!(Built { new_messages: 0, ..two.built.clone() }, three.built, "{name}");
        let rows = |p: &Path| {
            crate::sample::dump(p)
                .into_iter()
                .filter(|r| !r.starts_with("Versions") && !r.starts_with("sqlite_"))
                .collect::<Vec<_>>()
        };
        assert_eq!(rows(&two.history), rows(&three.history), "{name}");
        let data = Data::open(&three.history, Some("375000000001")).unwrap();
        assert_eq!(data.resolve_chat("Family").unwrap().messages, 1, "{name}");
        assert_eq!(records(&three.history, 10, false).len(), 2, "{name}: Dan's chat is not Alice's");
    });
}

#[test]
fn ids_taken_in_the_profile_become_negative_and_stay() {
    let mut ids = Ids::new([1, 2, 3].into_iter().collect());
    assert_eq!((ids.take(7), ids.take(2), ids.take(3), ids.take(-1)), (7, -1, -2, -3));
}

/// Spec 004: a source (another machine of the account) has a message this profile never had, and lacks one
/// this profile has. Added to the history, it brings its message as not seen in the profile and marks
/// nothing; a later update from the profile does not mark the added message deleted.
#[test]
fn an_added_source_brings_its_messages_and_marks_nothing() {
    both(|split, name| {
        let profile = first();
        let mut other = first();
        // the other machine lacks message 3 and has message 10, unknown here
        other.messages.retain(|m| m.0 != 3);
        other.messages.push((10, 6, 0, 10, 2, 110, 1, "from the laptop"));
        let source = run(split, None, &other);
        let copy = run(split, None, &profile);
        let added = add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!((added.messages, added.total), (1, 10), "{name}");
        let chat = texts(&copy.history, 10);
        assert!(chat.contains(&("from the laptop".to_string(), String::new())), "{name}: {chat:?}");
        assert!(chat.contains(&("secret".to_string(), String::new())), "{name}: the absence there is no deletion");
        let con = Connection::open(&copy.history).unwrap();
        assert_eq!(count(&con, "select count(*) from ViberdbDeleted").unwrap(), 0, "{name}");
        assert_eq!(count(&con, "select count(*) from ViberdbOrigin where Profile = 0").unwrap(), 1, "{name}");
        drop(con);
        // the next update from the profile: the message of the laptop stays, unmarked
        let next = run(split, Some(&copy.history), &profile);
        assert_eq!((next.built.messages, next.built.deleted), (10, 0), "{name}");
        // the same source again adds nothing
        let again = add_source(&next.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!((again.messages, again.total), (0, 10), "{name}");
    });
}

/// (Name, ClientName, Number) of a contact.
fn names(path: &Path, id: i64) -> (String, String, String) {
    let con = Connection::open(path).unwrap();
    con.query_row("select Name, ClientName, Number from Contact where ContactID = ?1", [id], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
    .unwrap()
}

/// Spec 004 FR-027: the profile does not know the name Alice gave in Viber, nor her name in the address book
/// and her number, which another contact took; the source knows them. The empty fields are filled from the
/// source, the number of another contact stays out, a field the profile has stays; the next update from the
/// profile keeps what was filled.
#[test]
fn a_contact_gets_what_only_the_other_history_knows_of_it() {
    both(|split, name| {
        let source = run(split, None, &first());
        let con = Connection::open(&source.history).unwrap();
        con.execute_batch(
            "update Contact set ClientName = 'Ally' where ContactID = 2;
                           update Contact set ClientName = 'Bobby' where ContactID = 3;",
        )
        .unwrap();
        drop(con);
        let mut profile = first();
        profile.contacts[1] = (2, "", "", "mid-alice");
        profile.contacts[2] = (3, "Bob", "+375000000002", "mid-bob");
        let copy = run(split, None, &profile);
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!(names(&copy.history, 2), ("Alice".into(), "Ally".into(), String::new()), "{name}");
        assert_eq!(names(&copy.history, 3), ("Bob".into(), "Bobby".into(), "+375000000002".into()), "{name}");
        let next = run(split, Some(&copy.history), &profile);
        assert_eq!(names(&next.history, 2), ("Alice".into(), "Ally".into(), String::new()), "{name}");
    });
}

/// One machine knows Alice by her Viber id only, the other by her phone only (under another id): the direct
/// chat is the same by its messages, not a second chat; the message only the source has goes into it, and
/// Alice of the history gets the phone and the name (004 FR-006, FR-027).
#[test]
fn a_direct_chat_known_by_another_key_is_found_by_its_messages() {
    both(|split, name| {
        let mut other = first();
        other.contacts[1] = (7, "Alice", "+375000000002", "");
        for (chat, c) in &mut other.members {
            if (*chat, *c) == (10, 2) {
                *c = 7;
            }
        }
        for m in &mut other.messages {
            if m.4 == 2 {
                m.4 = 7;
            }
        }
        other.reactions.clear();
        other.messages.push((10, 6, 0, 10, 7, 110, 1, "from the laptop"));
        let source = run(split, None, &other);
        let mut profile = first();
        profile.contacts[1] = (2, "", "", "mid-alice");
        let copy = run(split, None, &profile);
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!(chat_ids(&copy.history), [10, 20, 30], "{name}: no second chat");
        assert!(texts(&copy.history, 10).contains(&("from the laptop".into(), String::new())), "{name}");
        assert_eq!(names(&copy.history, 2), ("Alice".into(), String::new(), "+375000000002".into()), "{name}");
        let con = Connection::open(&copy.history).unwrap();
        assert_eq!(
            count(&con, "select count(*) from Contact where ContactID not in (1, 2, 3, 4)").unwrap(),
            0,
            "{name}"
        );
    });
}

#[test]
fn what_a_source_has_deleted_keeps_its_content_here_marked() {
    // 004 FR-009: the other machine has message 3 deleted for everyone and message 2 marked deleted in its
    // own backup copy; the history has both with their content: they stay, marked
    both(|split, name| {
        let mut other = first();
        for m in &mut other.messages {
            if m.0 == 3 {
                m.6 = DELETED_FOR_EVERYONE;
                m.7 = "";
            }
        }
        let source = run(split, None, &other);
        Connection::open(&source.history)
            .unwrap()
            .execute("insert into ViberdbDeleted values (2, 102, ?1, 'me')", [NOW - 5000])
            .unwrap();
        let copy = run(split, None, &first());
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        let chat = texts(&copy.history, 10);
        assert!(chat.contains(&("secret".to_string(), "everyone".to_string())), "{name}: {chat:?}");
        assert!(chat.contains(&("hello".to_string(), "me".to_string())), "{name}: {chat:?}");
        let con = Connection::open(&copy.history).unwrap();
        let noticed: i64 =
            con.query_row("select Noticed from ViberdbDeleted where Token = 102", [], |r| r.get(0)).unwrap();
        assert_eq!(noticed, NOW - 5000, "{name}: the time the source noticed it");
    });
}

#[test]
fn a_time_a_minute_away_in_a_source_is_reported_and_the_first_one_stays() {
    // 004 FR-010: the clock of the other machine was 2 minutes late for message 1, 1 minute for message 2
    both(|split, name| {
        let mut other = first();
        let copy = run(split, None, &first());
        let before = texts(&copy.history, 10);
        let late = records(&copy.history, 10, false)[0]["time"].clone();
        for m in &mut other.messages {
            match m.0 {
                1 => m.1 += 2,
                2 => m.1 += 1,
                _ => {}
            }
        }
        let source = run(split, None, &other);
        let added = add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!(added.apart, [(101, 120)], "{name}: a minute exactly is not more than a minute");
        assert_eq!(texts(&copy.history, 10), before, "{name}");
        assert_eq!(records(&copy.history, 10, false)[0]["time"], late, "{name}: the time of the copy stays");
    });
}

#[test]
fn reactions_of_a_source_come_with_its_messages_only() {
    // 004 FR-026: a reaction of the source on a message only the source has comes with it; one on a message
    // the history saw in the profile does not (the profile's reactions stay)
    both(|split, name| {
        let mut other = first();
        other.messages.push((10, 6, 0, 10, 2, 110, 1, "from the laptop"));
        other.reactions.push((53, 7, 10, 1, 203, 110));
        other.reactions.push((54, 8, 10, 1, 204, 101));
        let source = run(split, None, &other);
        let copy = run(split, None, &first());
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        let likes: Vec<String> = records(&copy.history, 10, true)
            .iter()
            .filter(|m| field(m, "type") == "reaction")
            .map(|m| field(m, "text").to_string())
            .collect();
        assert!(likes.iter().any(|t| t.contains("110") || t.contains("from the laptop")), "{name}: {likes:?}");
        assert_eq!(likes.len(), 2, "{name}: the profile's one and the source's on its own message: {likes:?}");
    });
}

/// The likes of a history of 27.x as (EventID, the token by its row of `LikeRelation`).
fn links(path: &Path) -> Vec<(i64, Option<i64>)> {
    let con = Connection::open(path).unwrap();
    let mut st = con
        .prepare(
            "select e.EventID, l.MessageToken from Events e left join LikeRelation l on l.LikeEventID = e.EventID
              where e.Type = 3 order by 1",
        )
        .unwrap();
    st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn a_like_carried_over_keeps_its_link_to_the_message() {
    let reactions = |path: &Path| records(path, 10, true).iter().filter(|m| field(m, "type") == "reaction").count();
    let mut other = first();
    other.messages.push((10, 6, 0, 10, 2, 110, 1, "from the laptop"));
    other.reactions.push((53, 7, 10, 1, 203, 110));
    let source = run(true, None, &other);
    let copy = run(true, None, &first());
    add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
    let linked = links(&copy.history);
    assert_eq!(linked.len(), 3);
    assert!(linked.contains(&(53, Some(110))) && linked.iter().all(|(_, token)| token.is_some()), "{linked:?}");
    // a copy made before lost the links: the next update gives them back, in place and in a new file
    let con = Connection::open(&copy.history).unwrap();
    con.execute("delete from LikeRelation where LikeEventID = 53", []).unwrap();
    drop(con);
    let next = run(true, Some(&copy.history), &first());
    assert_eq!(links(&next.history), linked);
    let broken = copy.history.with_extension("broken.db");
    std::fs::copy(&copy.history, &broken).unwrap();
    in_place(true, &copy.history, &first(), NOW, &[]).expect("in place");
    assert_eq!(links(&copy.history), linked);
    // and the translation to 83 finds them: the like of the source is among the reactions
    let up = run(false, Some(&broken), &first());
    assert_eq!(reactions(&up.history), 2);
}

/// The rows of a query of one column, as text.
fn column(path: &Path, sql: &str) -> Vec<String> {
    let con = Connection::open(path).unwrap();
    let mut st = con.prepare(sql).unwrap();
    st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

/// 004 FR-028: the state of the files and the metadata come with what they belong to.
#[test]
fn what_viber_keeps_beside_a_message_a_chat_and_a_contact_is_carried_over() {
    const WRONG: &str = "select 'event ' || e.EventID from Events e
          left join DownloadFile d on d.EventID = e.EventID left join EventsMetaData x on x.EventID = e.EventID
         where e.Token < 200 and (d.DownloadID is not 'd' || e.Token or x.Value is not 'm' || e.Token)
        union all select 'file ' || DownloadID from DownloadFile where EventID not in (select EventID from Events)
        union all select 'meta ' || Value from EventsMetaData where EventID not in (select EventID from Events)";
    const ROWIDS: &str = "select 'd ' || rowid || DownloadID from DownloadFile
        union all select 'e ' || rowid || Value from EventsMetaData
        union all select 'c ' || rowid || Value from ChatsMetaData
        union all select 'p ' || rowid || Value from ContactMetaData order by 1";
    const TOKENS: &str = "select 'chat ' || ChatToken from ChatsMetaData
        union all select 'contact ' || ContactToken from ContactMetaData order by 1";
    both(|split, name| {
        // another installation: ids the history has for other rows, a person, a direct chat and a group more
        let mut other = first();
        other.contacts.push((5, "Dan", "+375000000005", "mid-dan"));
        other.chats.extend([(40, "", 0, 0, 255), (50, "Work", 7003, 4, 255)]);
        other.members.extend([(40, 1), (40, 5), (50, 1), (50, 5)]);
        other.messages.retain(|m| m.5 != 104);
        other.messages.extend([
            (4, 9, 0, 40, 5, 120, 1, "from Dan"),
            (12, 10, 0, 50, 5, 121, 1, "at work"),
            (13, 11, 0, 10, 2, 122, 1, "from the laptop"),
        ]);
        let source = run(split, None, &other);
        let copy = run(split, None, &first());
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!(column(&copy.history, WRONG), [""; 0], "{name}");
        assert_eq!(column(&copy.history, TOKENS), column(&source.history, TOKENS), "{name}");
        // the next updates keep them, a new row of the profile moves none of them
        let rowids = column(&copy.history, ROWIDS);
        let mut later = first();
        later.messages.push((14, 12, 0, 10, 2, 130, 1, "new"));
        let next = run(split, Some(&copy.history), &later);
        assert_eq!(column(&next.history, WRONG), [""; 0], "{name}");
        let after = column(&next.history, ROWIDS);
        assert_eq!(after.len(), rowids.len() + 2, "{name}");
        assert!(rowids.iter().all(|r| after.contains(r)), "{name}: {rowids:?} {after:?}");
        in_place(split, &copy.history, &later, NOW, &[]).expect("in place");
        assert_eq!(column(&copy.history, ROWIDS), after, "{name}");
        // nothing comes for a message of a chat the filter of the copy skips
        let all = crate::backup::filter::ChatFilter::default();
        let bare = run(split, None, &first());
        add_source_filtered(&bare.history, &source.history, "375000000001", NOW, (&[10].into(), &all, "s")).unwrap();
        assert_eq!(column(&bare.history, WRONG), [""; 0], "{name}");
        assert_eq!(column(&bare.history, "select DownloadID from DownloadFile where DownloadID = 'd122'"), [""; 0]);
    });
}

/// 004 FR-028: a copy made before the side tables were carried gets them when the source is added again.
#[test]
fn a_source_added_again_gives_what_an_older_version_left_out() {
    const SIDES: &str = "select 'd' || DownloadID || ' ' || EventID from DownloadFile
        union all select Value || ' ' || EventID from EventsMetaData
        union all select ContactToken from ContactMetaData order by 1";
    both(|split, name| {
        let mut other = first();
        other.messages.push((13, 11, 0, 10, 2, 122, 1, "from the laptop"));
        let source = run(split, None, &other);
        let copy = run(split, None, &first());
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        let whole = column(&copy.history, SIDES);
        let con = Connection::open(&copy.history).unwrap();
        // 101 is in the profile: what it lacks there is the state of the profile, a source does not change it
        con.execute_batch(
            "delete from DownloadFile where DownloadID in ('d122', 'd101');
             delete from EventsMetaData where Value = 'm122';
             delete from ContactMetaData where ContactToken = 'mid-bob';",
        )
        .unwrap();
        drop(con);
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        let filled = column(&copy.history, SIDES);
        let left: Vec<&String> = whole.iter().filter(|r| !filled.contains(r)).collect();
        assert_eq!(left, ["dd101 1"], "{name}");
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!(column(&copy.history, SIDES), filled, "{name}: nothing twice");
        // a message that has a state of its file keeps that one alone
        let con = Connection::open(&copy.history).unwrap();
        con.execute("update DownloadFile set DownloadID = 'own' where DownloadID = 'd122'", []).unwrap();
        drop(con);
        add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert!(!column(&copy.history, SIDES).iter().any(|r| r.starts_with("dd122")), "{name}");
        // the next update from the profile keeps what the source gave
        let next = run(split, Some(&copy.history), &first());
        assert!(column(&next.history, SIDES).iter().any(|r| r == "mid-bob"), "{name}");
    });
}

#[test]
fn the_journal_of_a_source_is_merged_without_repeats() {
    // 004 FR-025: the journal of members of a source copy goes into the history; an event the history has
    // already (the same member, chat, change and time) is not repeated
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        later.members.retain(|m| *m != (20, 3));
        later.members.push((20, 4));
        let two = run(split, Some(&one.history), &later);
        // the source is this history itself, with one more event of its own
        let source = two.history.with_extension("source.db");
        std::fs::copy(&two.history, &source).unwrap();
        Connection::open(&source)
            .unwrap()
            .execute("insert into ViberdbMembers values (20, 2, 'left', ?1)", [NOW - 1000])
            .unwrap();
        add_source(&two.history, &source, "375000000001", NOW).unwrap();
        let con = Connection::open(&two.history).unwrap();
        assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 3, "{name}: two of its own, one new");
    });
}

#[test]
fn a_newer_source_takes_the_history_up() {
    // the copy in 69, the source in 83 with a message of its own: the history goes up to 83 and gets it
    let copy = run(true, None, &first());
    let mut other = first();
    other.messages.push((10, 6, 0, 10, 2, 110, 1, "from the laptop"));
    let source = run(false, None, &other);
    let added = add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
    assert_eq!((added.messages, added.total, added.schema), (1, 10, Some(83)));
    assert!(texts(&copy.history, 10).contains(&("from the laptop".to_string(), String::new())));
    let con = Connection::open(&copy.history).unwrap();
    assert_eq!(count(&con, "select count(*) from sqlite_master where name = 'Messages'").unwrap(), 0);
    assert_eq!(count(&con, "select count(*) from ViberdbOrigin where Schema = 69").unwrap(), 9, "translated");
    assert_eq!(count(&con, "select count(*) from ViberdbDeleted").unwrap(), 0);
}

/// Makes the event `id` of the history at `path` an edit of the message `of` (Info.edit.token), as Viber
/// writes one: an event of its own with the new text, the message itself showing it too.
pub(super) fn edit(path: &Path, split: bool, id: i64, of: i64) {
    let table = if split { "Messages" } else { "Events" };
    let info = format!(r#"{{"edit":{{"token":{of}}}}}"#);
    Connection::open(path)
        .unwrap()
        .execute(&format!("update {table} set Info = ?1 where EventID = ?2"), rusqlite::params![info, id])
        .unwrap();
}

#[test]
fn a_later_edit_of_a_source_wins_on_a_message_only_sources_had() {
    // 004 FR-008, R2: the laptop wrote "v1" (never in this profile); the phone of the same number edited it
    // to "v2" later. Whichever source comes first, the copy ends with "v2", edited; a message the profile
    // showed keeps the profile's text whatever a source has
    both(|split, name| {
        let profile = first();
        let mut a = first();
        a.messages.push((10, 6, 0, 10, 2, 110, 1, "v1"));
        let mut b = first();
        b.messages[0] = (1, 0, 0, 10, 2, 101, 1, "hi, edited elsewhere");
        b.messages.push((10, 6, 0, 10, 2, 110, 1, "v2"));
        b.messages.push((11, 8, 0, 10, 2, 111, 1, "v2"));
        b.messages.push((12, 9, 0, 10, 2, 112, 1, "hi, edited elsewhere"));
        let source = |h: &Hist, edited: bool| {
            let r = run(split, None, h);
            if edited {
                edit(&r.history, split, 11, 110);
                edit(&r.history, split, 12, 101);
            }
            r
        };
        for b_first in [false, true] {
            let (one, two) =
                if b_first { (source(&b, true), source(&a, false)) } else { (source(&a, false), source(&b, true)) };
            let copy = run(split, None, &profile);
            add_source(&copy.history, &one.history, "375000000001", NOW).unwrap();
            add_source(&copy.history, &two.history, "375000000001", NOW).unwrap();
            let shown: Vec<(String, bool)> = records(&copy.history, 10, false)
                .iter()
                .map(|m| (field(m, "text").to_string(), m["edited"] == true))
                .collect();
            assert!(shown.contains(&("v2".to_string(), true)), "{name}: {shown:?}");
            assert!(!shown.iter().any(|(t, _)| t == "v1"), "{name}: {shown:?}");
            assert!(shown.iter().any(|(t, _)| t == "hi"), "{name}: the profile's text stays: {shown:?}");
            let con = Connection::open(&copy.history).unwrap();
            let unseen = "select count(*) from ViberdbOrigin o join Events e using (EventID) where e.Token = 110 and o.Profile = 0";
            assert_eq!(count(&con, unseen).unwrap(), 1, "{name}: still a message no profile showed");
            drop(con);
            // the next update from the profile marks nothing
            let next = run(split, Some(&copy.history), &profile);
            assert_eq!(next.built.deleted, 0, "{name}");
        }
    });
}

#[test]
fn an_edit_is_not_a_message_of_its_own_in_the_counts() {
    // the counts of the manifest and of the report are those of the commands
    both(|split, name| {
        let mut h = first();
        let shown = records(&run(split, None, &h).history, 10, false).len();
        let plain = run(split, None, &h).built;
        h.messages.push((11, 8, 0, 10, 2, 111, 1, "hi, edited"));
        h.messages.push((12, 9, 0, 10, 2, 112, 1, "an edit whose message is not here"));
        let source = run(split, None, &h);
        edit(&source.history, split, 11, 101);
        edit(&source.history, split, 12, 999);
        let held = holding(&source.history).unwrap();
        assert_eq!(held.messages, plain.messages + 1, "{name}");
        assert_eq!(records(&source.history, 10, false).len(), shown + 1, "{name}: as the reading shows");
        let copy = run(split, None, &first());
        let added = add_source(&copy.history, &source.history, "375000000001", NOW).unwrap();
        assert_eq!((added.messages, added.total), (1, plain.messages + 1), "{name}");
        // the edit itself is in the copy: the message is edited there
        let con = Connection::open(&copy.history).unwrap();
        assert_eq!(count(&con, "select count(*) from Events where Token = 111").unwrap(), 1, "{name}");
    });
}

#[test]
fn what_the_owner_deleted_leaves_the_copy_where_the_policy_says() {
    // spec 020: Alice's "hi" deleted for everyone by her, the owner's own "hello" deleted for everyone by the
    // owner, Alice's "secret" deleted for the owner (the row is gone)
    both(|split, name| {
        let one = run(split, None, &first());
        let mut later = first();
        later.messages.retain(|m| m.5 != 103);
        later.messages[0] = (1, 0, 0, 10, 2, 101, DELETED_FOR_EVERYONE, "");
        later.messages[1] = (2, 1, 1, 10, 1, 102, DELETED_FOR_EVERYONE, "");
        let build_with = |previous: &Path, forget: &Forget| {
            let dir = tempfile::tempdir().unwrap();
            let history = dir.path().join("h.db");
            make(&history, split, &later);
            let built =
                build_forgetting(&history, Some(previous), "375000000001", NOW, (forget, &HashSet::new())).unwrap();
            (dir, history, built)
        };
        let (_d, kept, built) = build_with(&one.history, &Forget::Nothing);
        assert!(built.dropped.is_empty(), "{name}");
        let all = texts(&kept, 10);
        assert!(all.contains(&("hi".into(), "everyone".into())) && all.contains(&("hello".into(), "everyone".into())));
        assert!(all.contains(&("secret".into(), "me".into())), "{name}: {all:?}");

        let (_d, gone, built) = build_with(&one.history, &Forget::All);
        let mut dropped = built.dropped.clone();
        dropped.sort_unstable();
        assert_eq!(dropped, [102, 103], "{name}");
        let left = texts(&gone, 10);
        assert!(left.contains(&("hi".into(), "everyone".into())), "{name}: what others deleted stays: {left:?}");
        assert!(!left.iter().any(|(t, _)| t == "hello" || t == "secret"), "{name}: {left:?}");
        assert_eq!(built.deleted, 1, "{name}");

        // only in the chats listed: chat 10 is not, so everything stays
        let (_d, _, built) = build_with(&one.history, &Forget::Chats([20].into()));
        assert!(built.dropped.is_empty(), "{name}");

        // what an earlier run kept marked leaves at the next run with the policy
        let (_d2, again, built) = build_with(&kept, &Forget::All);
        let mut dropped = built.dropped.clone();
        dropped.sort_unstable();
        assert_eq!(dropped, [102, 103], "{name}");
        assert!(!texts(&again, 10).iter().any(|(t, _)| t == "hello" || t == "secret"), "{name}");
    });
}

/// Builds the history of `profile` with `previous` carried over and the chats of `skip` left out (spec 021).
fn run_skipping(split: bool, previous: Option<&Path>, profile: &Hist, skip: &[i64]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    let history = dir.path().join("history.db");
    make(&history, split, profile);
    let skip: HashSet<i64> = skip.iter().copied().collect();
    let built = build_forgetting(&history, previous, "375000000001", NOW, (&Forget::Nothing, &skip)).unwrap();
    drop_skipped(&history, &skip).unwrap();
    Run { _dir: dir, history, built }
}

fn chat_ids(path: &Path) -> Vec<i64> {
    let con = Connection::open(path).unwrap();
    let mut st = con.prepare("select ChatID from ChatInfo order by ChatID").unwrap();
    st.query_map([], |r| r.get(0)).unwrap().collect::<rusqlite::Result<_>>().unwrap()
}

#[test]
fn a_skipped_chat_is_not_in_a_new_history() {
    both(|split, name| {
        let r = run_skipping(split, None, &first(), &[30]);
        assert_eq!((r.built.messages, r.built.new_messages), (4, 4), "{name}");
        assert_eq!(chat_ids(&r.history), [10, 20], "{name}: no record either");
        assert!(texts(&r.history, 30).is_empty(), "{name}");
    });
}

#[test]
fn a_chat_skipped_later_keeps_its_messages_unmarked() {
    both(|split, name| {
        let one = run(split, None, &first());
        // later the profile lost a post and the group got a new message; both chats are skipped now
        let mut later = first();
        later.messages.retain(|m| m.5 != 109);
        later.messages.push((12, 9, 0, 20, 3, 112, 1, "later"));
        later.members.push((20, 4));
        let two = run_skipping(split, Some(&one.history), &later, &[20, 30]);
        assert_eq!(texts(&two.history, 20), pairs(&[("family news", "")]), "{name}: nothing new, no mark");
        assert_eq!(
            texts(&two.history, 30),
            pairs(&[("pinned", ""), ("post 1", ""), ("post 2", ""), ("post 3", ""), ("post 4", "")]),
            "{name}: what the profile lost is not marked deleted"
        );
        assert_eq!(chat_ids(&two.history), [10, 20, 30], "{name}");
        let con = Connection::open(&two.history).unwrap();
        assert_eq!(count(&con, "select count(*) from ViberdbMembers").unwrap(), 0, "{name}: no journal of members");
        assert_eq!(count(&con, "select count(*) from ViberdbDeleted").unwrap(), 0, "{name}");
        // the reaction of Alice on the family news stays with its message
        assert_eq!(records(&two.history, 20, true).len(), 2, "{name}: the message and its reaction");
    });
}

/// The rows of the history at `path`.
fn rows(path: &Path) -> Vec<String> {
    crate::sample::dump(path)
}

/// `history` brought up to `profile` in place; None when it asks for a new file.
fn in_place(split: bool, history: &Path, profile: &Hist, now_ms: i64, skip: &[i64]) -> Option<Built> {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache.db");
    make(&cache, split, profile);
    let mut con = Connection::open_in_memory().unwrap();
    let bytes = std::fs::read(&cache).unwrap();
    con.deserialize_read_exact(rusqlite::MAIN_DB, bytes.as_slice(), bytes.len(), false).unwrap();
    let skip = skip.iter().copied().collect();
    update(&con, history, ("375000000001", now_ms), (&Forget::Nothing, &skip), || Ok(())).unwrap()
}

/// #288: a history updated in place is the one a new file would be, whatever changed.
#[test]
fn an_update_in_place_gives_the_history_a_new_file_would_have() {
    both(|split, name| {
        let mut later = first();
        later.messages.retain(|m| m.5 != 103);
        later.messages[1] = (2, 1, 1, 10, 1, 102, DELETED_FOR_EVERYONE, "");
        later.messages.push((10, 8, 0, 10, 2, 110, 1, "new"));
        later.members.retain(|m| m != &(20, 3));
        // two contacts exchange a value Viber keeps unique, one changes the case of a letter
        (later.contacts[1].2, later.contacts[2].2) = (later.contacts[2].2, later.contacts[1].2);
        later.contacts[3].1 = "carol";
        let fresh = Hist {
            contacts: vec![(1, "Me", "+375000000001", "mid-me"), (2, "Dan", "+375000000009", "mid-dan")],
            chats: vec![(10, "", 0, 0, 255)],
            members: vec![(10, 1), (10, 2)],
            messages: vec![(1, 2, 0, 10, 2, 900, 1, "other"), (3, 3, 0, 10, 2, 901, DELETED_FOR_EVERYONE, "")],
            reactions: vec![],
        };
        let start = run(split, None, &first());
        let mut file = start.history.clone();
        let mut kept = Vec::new();
        for (i, (profile, skip)) in
            [(later, vec![]), (first(), vec![20]), (fresh.clone(), vec![]), (first(), vec![]), (fresh, vec![])]
                .into_iter()
                .enumerate()
        {
            let dir = tempfile::tempdir().unwrap();
            let current = dir.path().join("current.db");
            std::fs::copy(&file, &current).unwrap();
            let next = dir.path().join("next.db");
            make(&next, split, &profile);
            let set = skip.iter().copied().collect();
            let built = build_forgetting(&next, Some(&file), "375000000001", NOW, (&Forget::Nothing, &set)).unwrap();
            drop_skipped(&next, &set).unwrap();
            let updated = in_place(split, &current, &profile, NOW, &skip).expect("in place");
            assert_eq!(rows(&current), rows(&next), "{name} {i}");
            assert_eq!((updated.new_messages, updated.deleted), (built.new_messages, built.deleted), "{name} {i}");
            file = next;
            kept.push(dir);
        }
    });
}

#[test]
fn other_tables_ask_for_a_new_file() {
    both(|split, name| {
        let one = run(split, None, &first());
        Connection::open(&one.history).unwrap().execute_batch("create index of_mine on Contact(Name)").unwrap();
        let before = std::fs::read(&one.history).unwrap();
        assert!(in_place(split, &one.history, &first(), NOW, &[]).is_none(), "{name}");
        assert_eq!(std::fs::read(&one.history).unwrap(), before, "{name}: nothing is written");
    });
}
