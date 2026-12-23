//! The deletion journal of a sync (spec 013): deletions for oneself and for everyone, freed and cut
//! pages, the cleanup of a community, a rebuild, a damaged journal.

use super::tests::{Fixture, fixture_with, quiet};
use super::update::sync_with;
use super::*;
use crate::base::error::fail;
use crate::store::journal;

/// A chat with Alice (10) and a group (20, "Club"), 600 messages alternating between them; message 2 is
/// a pin. `merged`: the 29.x layout, else 27.x (Events + Messages).
fn viber_history(merged: bool) -> String {
    let common = "create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Flags INT);
        create table ChatRelation(ChatID INT, ContactID INT);
        insert into ChatInfo values (10, '', 0), (20, 'Club', 4);
        insert into ChatRelation values (10, 1), (10, 2), (20, 1), (20, 2), (20, 3);";
    let n = "with recursive n(i) as (select 1 union all select i + 1 from n where i < 600)";
    let chat = "case when i % 2 = 1 then 10 else 20 end";
    let code = "case when i = 2 then 15 else 1 end";
    if merged {
        format!(
            "{common}
            create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT,
                ChatID INT, ContactID INT, Token INT, MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT,
                ThumbnailPath TEXT);
            create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, ChatID INT,
                ContactID INT, Token INT, MessageToken INT);
            {n} insert into Events select i, 1765000000000 + i * 1000, 0, {chat}, 2, 1000000 + i, {code},
                printf('message %d %0100d', i, i), null, '', '' from n;"
        )
    } else {
        format!(
            "{common}
            create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INT, Direction INT,
                Type INT, ChatID INT, ContactID INT, Token INT);
            create table Messages(EventID INTEGER PRIMARY KEY, Type INT, Body TEXT, Info TEXT,
                PayloadPath TEXT, ThumbnailPath TEXT);
            {n} insert into Events select i, 1765000000000 + i * 1000, 0, 0, {chat}, 2, 1000000 + i from n;
            {n} insert into Messages select i, {code}, printf('message %d %0100d', i, i), null, '', '' from n;"
        )
    }
}

/// SQL of Viber deleting messages `which` (a condition on EventID) for oneself.
fn delete_for_me(merged: bool, which: &str) -> String {
    if merged {
        format!("delete from Events where {which}")
    } else {
        format!(
            "delete from Messages where EventID in (select EventID from Events where {which});
                 delete from Events where {which}"
        )
    }
}

fn delete_for_everyone(merged: bool, id: i64) -> String {
    if merged {
        format!("update Events set MessageType = 72, Body = null where EventID = {id}")
    } else {
        format!("update Messages set Type = 72, Body = null where EventID = {id}")
    }
}

/// The deletions of the journal after the first build: (kind, event id).
fn journal(f: &Fixture) -> Vec<(String, Option<i64>)> {
    let j = journal::Journal::open(&f.cache.deleted).unwrap().unwrap();
    j.after(0, None).unwrap().into_iter().map(|e| (e.kind, e.event_id)).collect()
}

fn layouts() -> [(&'static str, bool); 2] {
    [("27.x", false), ("29.x", true)]
}

#[test]
fn a_sync_notices_deletions_for_oneself_and_for_everyone() {
    for (name, merged) in layouts() {
        let mut f = fixture_with(4096, &viber_history(merged));
        assert!(f.sync().rebuilt);
        assert_eq!(journal(&f), [("gap".to_string(), None)], "{name}: the first build is a gap");
        // an old message for oneself, a new one for everyone, and a new message
        let steps = [
            delete_for_me(merged, "EventID = 3"),
            delete_for_everyone(merged, 597),
            delete_for_me(merged, "EventID = 600"),
        ];
        f.viber_writes(&steps.iter().map(String::as_str).collect::<Vec<_>>());
        let r = f.sync();
        assert_eq!((r.sync, r.rebuilt, r.deleted), (Sync::Fresh, false, 3), "{name}: {r:?}");
        assert!(r.rewritten <= 6, "{name}: only the pages of the rows: {r:?}");
        let got = journal(&f);
        assert_eq!(
            got[1..],
            [("me".into(), Some(3)), ("everyone".into(), Some(597)), ("me".into(), Some(600))],
            "{name}"
        );
        f.check();

        // nothing changed, or a checkpoint: the journal is not written
        let before = (fs::read(&f.cache.deleted).unwrap(), fs::metadata(&f.cache.deleted).unwrap().modified().unwrap());
        assert_eq!(f.sync().deleted, 0);
        f.viber_checkpoints();
        assert_eq!(f.sync().sync, Sync::Current);
        // a new message: pages change, but nothing was deleted
        let new = if merged {
            "insert into Events(TimeStamp, ChatID, Token, MessageType, Body) values (1766000000000, 10, 9, 1, 'new')"
        } else {
            "insert into Events(TimeStamp, Type, ChatID, Token) values (1766000000000, 0, 10, 9)"
        };
        f.viber_writes(&[new]);
        assert_eq!((f.sync().sync, f.sync().deleted), (Sync::Fresh, 0));
        let after = (fs::read(&f.cache.deleted).unwrap(), fs::metadata(&f.cache.deleted).unwrap().modified().unwrap());
        assert_eq!(before, after, "{name}: no deletion, no write");
    }
}

#[test]
fn rows_of_freed_and_cut_pages_count() {
    for (name, merged) in layouts() {
        let mut f = fixture_with(1024, &viber_history(merged));
        f.sync();
        // a long run of messages: whole leaf pages go to the free list without being written
        f.viber_writes(&[&delete_for_me(merged, "EventID between 100 and 400")]);
        assert_eq!(f.sync().deleted, 301, "{name}");
        f.check();
        // VACUUM: the file shrinks, rows move; another deletion among them
        f.viber_writes(&[&delete_for_me(merged, "EventID = 41"), "VACUUM"]);
        let r = f.sync();
        assert!(r.cut > 0, "{name}: {r:?}");
        assert_eq!(r.deleted, 1, "{name}");
        assert_eq!(journal(&f).last().unwrap(), &("me".to_string(), Some(41)));
        f.check();
    }
}

#[test]
fn a_community_cleaned_by_viber_is_no_deletion() {
    for (name, merged) in layouts() {
        let mut f = fixture_with(4096, &viber_history(merged));
        f.sync();
        // Viber keeps the last 150 messages of the group (and its old pin, message 2)
        f.viber_writes(&[&delete_for_me(merged, "ChatID = 20 and EventID between 3 and 300")]);
        assert_eq!(f.sync().deleted, 0, "{name}: older than the oldest one left");
        // within what is left it is a deletion; in a direct chat always
        f.viber_writes(&[&delete_for_me(merged, "EventID in (500, 1, 5)")]);
        assert_eq!(f.sync().deleted, 3, "{name}");
        // a group with fewer than 100 messages left: cleared, not cleaned
        f.viber_writes(&[&delete_for_me(merged, "ChatID = 20 and EventID between 302 and 560")]);
        assert_eq!(f.sync().deleted, 129, "{name}");
    }
}

#[test]
fn a_rebuild_compares_with_the_old_cache_or_leaves_a_gap() {
    for (name, merged) in layouts() {
        let mut f = fixture_with(4096, &viber_history(merged));
        f.sync();
        f.viber_writes(&[&delete_for_me(merged, "EventID = 9")]);
        let r = sync_with(&f.cache, &f.src(), true, &mut quiet()).unwrap();
        assert_eq!((r.rebuilt, r.deleted), (true, 1), "{name}: compared with the old cache");
        assert_eq!(journal(&f).last().unwrap(), &("me".to_string(), Some(9)));

        // an interrupted sync: the old cache cannot be trusted, a gap
        f.viber_writes(&[&delete_for_me(merged, "EventID = 11")]);
        let mut hooks = quiet();
        hooks.written = Box::new(|_| fail("killed"));
        assert!(sync_with(&f.cache, &f.src(), false, &mut hooks).is_err());
        let r = f.sync();
        assert_eq!((r.rebuilt, r.deleted), (true, 0), "{name}");
        assert_eq!(journal(&f).last().unwrap(), &("gap".to_string(), None), "{name}");
        f.check();
    }
}

#[test]
fn a_damaged_journal_starts_anew() {
    let mut f = fixture_with(4096, &viber_history(true));
    f.sync();
    fs::write(&f.cache.deleted, b"not a database").unwrap();
    f.viber_writes(&[&delete_for_me(true, "EventID = 9")]);
    assert_eq!(f.sync().deleted, 0);
    assert_eq!(journal(&f), [("gap".to_string(), None)]);
}
