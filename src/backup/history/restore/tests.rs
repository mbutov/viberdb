use super::*;
use crate::backup::history::tests::{Hist, MIN, NOW, T0, both, edit, first, make, records, run};
use crate::base::json::field;
use crate::viber::codes::CALL;

const PHONE: &str = "375000000001";

/// The profile `h` filled from the history at `copy`, written to a file; the database it was, too.
struct Filled {
    dir: tempfile::TempDir,
    done: Restored,
}

impl Filled {
    fn path(&self) -> std::path::PathBuf {
        self.dir.path().join("viber.db")
    }

    fn con(&self) -> Connection {
        Connection::open(self.path()).unwrap()
    }

    fn count(&self, q: &str) -> i64 {
        self.con().query_row(q, [], |r| r.get(0)).unwrap()
    }

    fn texts(&self, chat: i64) -> Vec<String> {
        records(&self.path(), chat, false).iter().map(|m| field(m, "text").to_string()).collect()
    }
}

fn fill_file(profile: &Path, copy: &Path, wanted: &Wanted) -> Result<Filled> {
    let mut con = Connection::open_in_memory().unwrap();
    put(&mut con, "main", &std::fs::read(profile).unwrap())?;
    let done = restore(&mut con, copy, PHONE, wanted)?;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("viber.db"), &*con.serialize(MAIN_DB).unwrap()).unwrap();
    Ok(Filled { dir, done })
}

fn fill(split: bool, profile: &Hist, copy: &Path, wanted: &Wanted) -> Filled {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile.db");
    make(&path, split, profile);
    fill_file(&path, copy, wanted).unwrap()
}

/// `first` after Viber was installed anew: the last message of Alice only, other ids, no Bob, no group.
fn anew() -> Hist {
    let h = first();
    Hist {
        contacts: vec![h.contacts[0], (7, "Alice", "+375000000002", "mid-alice")],
        chats: vec![(3, "", 0, 0, 255), (4, "News", 7002, 4, crate::viber::codes::COMMUNITY)],
        members: vec![(3, 1), (3, 7), (4, 1)],
        messages: vec![(1, 2, 0, 3, 7, 103, 1, "secret"), (2, 9, 0, 3, 7, 190, 1, "after the copy")],
        reactions: vec![],
    }
}

#[test]
fn what_viber_lost_comes_back_and_its_own_rows_stay() {
    both(|split, name| {
        let copy = run(split, None, &first());
        let f = fill(split, &anew(), &copy.history, &Wanted::default());
        assert_eq!(f.texts(3), ["hi", "hello", "secret", "after the copy"], "{name}: in the order of time");
        let d = &f.done;
        assert_eq!((d.messages, d.chats, d.reactions, d.posts), (3, 1, 2, 5), "{name}: the community is Viber's");
        let group = f.count("select ChatID from ChatInfo where Token = 7001");
        assert_eq!(f.texts(group), ["family news"], "{name}");
        assert_eq!(f.count("select count(*) from ChatRelation where ChatID > 4"), 3, "{name}: the members");
        // a database of Viber: its trigger, its kind of ids, nothing of viberdb
        assert_eq!(f.count("select count(*) from sqlite_master where name like 'Viberdb%'"), 0, "{name}");
        assert_eq!(f.count("select count(*) from sqlite_master where type = 'trigger'"), i64::from(split), "{name}");
        assert_eq!(f.count("select min(EventID) from Events"), 1, "{name}");
        let kept = "select count(*) from Events where (EventID = 1 and Token = 103) or (EventID = 2 and Token = 190)";
        assert_eq!(f.count(kept), 2, "{name}");
        assert_eq!(
            f.count("select seq >= (select max(EventID) from Events) from sqlite_sequence where name = 'Events'"),
            1
        );
        // a reaction is on its message
        let liked = records(&f.path(), 3, true);
        assert!(liked.iter().any(|m| field(m, "type") == "reaction"), "{name}: {liked:?}");

        let again = fill_file(&f.path(), &copy.history, &Wanted::default()).unwrap().done;
        assert_eq!((again.messages, again.chats, again.contacts, again.reactions), (0, 0, 0, 0), "{name}: once");
    });
}

#[test]
fn deleted_messages_stay_out_unless_asked_for() {
    both(|split, name| {
        let before = run(split, None, &first());
        let mut now = first();
        now.messages.retain(|m| m.5 != 103); // the owner deleted "secret"
        now.messages[2].6 = crate::viber::codes::DELETED_FOR_EVERYONE; // Bob took "family news" back
        let copy = run(split, Some(&before.history), &now);
        let f = fill(split, &anew_without_secret(), &copy.history, &Wanted::default());
        assert_eq!((f.done.deleted, f.done.deleted_everyone), (1, 1), "{name}");
        assert_eq!(f.texts(3), ["hi", "hello", "after the copy"], "{name}");
        assert_eq!(f.done.chats, 0, "{name}: a chat that brings nothing is not added");
        let f = fill(split, &anew_without_secret(), &copy.history, &Wanted { deleted: true, ..Wanted::default() });
        assert_eq!((f.done.deleted, f.done.deleted_everyone), (0, 1), "{name}");
        assert_eq!(f.texts(3), ["hi", "hello", "secret", "after the copy"], "{name}");
    });
}

fn anew_without_secret() -> Hist {
    let mut h = anew();
    h.messages.remove(0);
    h
}

#[test]
fn only_what_was_chosen_comes_back() {
    both(|split, name| {
        let copy = run(split, None, &first());
        let one = Wanted { chats: Some(HashSet::from([20])), ..Wanted::default() };
        let f = fill(split, &anew(), &copy.history, &one);
        // Bob wrote there; Carol is of no message
        assert_eq!((f.done.messages, f.done.chats, f.done.contacts), (1, 1, 1), "{name}");
        let time = Wanted { since: Some(T0 + MIN), until: Some(T0 + 3 * MIN), ..Wanted::default() };
        let f = fill(split, &anew(), &copy.history, &time);
        assert_eq!((f.texts(3), f.done.messages), (vec!["hello".into(), "secret".into(), "after the copy".into()], 1));
    });
}

#[test]
fn an_edit_comes_with_its_message_only() {
    both(|split, name| {
        let mut h = first();
        h.messages.push((11, 8, 0, 10, 2, 111, 1, "hi, edited"));
        h.messages.push((12, 9, 0, 10, 2, 112, 1, "secret, edited"));
        let copy = run(split, None, &h);
        edit(&copy.history, split, 11, 101);
        edit(&copy.history, split, 12, 103);
        let f = fill(split, &anew(), &copy.history, &Wanted::default());
        assert_eq!(f.done.messages, 3, "{name}: an edit is not counted");
        assert_eq!(f.count("select count(*) from Events where Token = 111"), 1, "{name}");
        // the text of the message in the profile would not match the edit
        assert_eq!(f.count("select count(*) from Events where Token = 112"), 0, "{name}");
    });
}

/// Alice as two contacts: her number with the owner's messages (3), her Viber id with hers (5).
fn split_chats() -> Hist {
    let h = anew();
    Hist {
        contacts: vec![h.contacts[0], (7, "Alice", "+375000000002", ""), (8, "", "", "mid-alice")],
        chats: vec![(3, "", 0, 0, 255), (5, "", 0, 0, 255)],
        members: vec![(3, 1), (3, 7), (5, 1), (5, 8)],
        messages: vec![(1, 1, 1, 3, 1, 102, 1, "hello"), (2, 2, 0, 5, 8, 103, 1, "secret")],
        reactions: vec![],
    }
}

#[test]
fn the_two_chats_of_one_person_are_joined_when_asked() {
    both(|split, name| {
        let mut h = first();
        h.contacts.retain(|c| c.0 <= 3);
        let copy = run(split, None, &h);
        let f = fill(split, &split_chats(), &copy.history, &Wanted::default());
        let [p] = &f.done.pairs[..] else { panic!("{name}: {:?}", f.done.pairs) };
        assert_eq!((p.chats, p.proof, p.joined, p.name.as_str()), ((3, 5), Proof::Copy, false, "Alice"), "{name}");
        let f = fill(split, &split_chats(), &copy.history, &Wanted { join: true, ..Wanted::default() });
        assert!(f.done.pairs[0].joined, "{name}");
        assert_eq!(f.texts(3), ["hi", "hello", "secret"], "{name}");
        assert_eq!(f.count("select count(*) from ChatInfo where ChatID = 5"), 0, "{name}");
        assert_eq!(f.count("select count(*) from Contact where MID = 'mid-alice' and Number = '+375000000002'"), 1);
        assert_eq!(f.count("select count(*) from Events where ContactID = 8 or ChatID = 5"), 0, "{name}");
    });
}

#[test]
fn the_same_name_is_no_proof() {
    both(|split, name| {
        let mut h = split_chats();
        h.contacts[2] = (8, "Alice", "", "mid-another");
        let mut none = first();
        none.contacts.truncate(1);
        none.chats.clear();
        none.members.clear();
        none.messages.clear();
        none.reactions.clear();
        let copy = run(split, None, &none);
        let f = fill(split, &h, &copy.history, &Wanted { join: true, ..Wanted::default() });
        let [p] = &f.done.pairs[..] else { panic!("{name}: {:?}", f.done.pairs) };
        assert_eq!((p.proof, p.joined), (Proof::Name, false), "{name}");
        assert_eq!(f.count("select count(*) from ChatInfo"), 2, "{name}");
    });
}

#[test]
fn nothing_added_is_unread_or_waits_to_be_sent() {
    let columns = "alter table ChatInfo add LastReadMessageToken integer default 0;
         alter table ChatInfo add LastSeenMessageToken integer default 0;
         alter table ChatInfo add LastReadMessageId integer default 0;";
    let copy = run(false, None, &first());
    let con = Connection::open(&copy.history).unwrap();
    con.execute_batch(&format!(
        "{columns} alter table Events add MessageStatus integer default 0;
         update ChatInfo set LastReadMessageToken = 1, LastReadMessageId = 77 where ChatID = 20;
         update Events set MessageStatus = 128 where Token = 102;"
    ))
    .unwrap();
    drop(con);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("profile.db");
    make(&path, false, &anew());
    let status = "alter table Events add MessageStatus integer default 0;";
    Connection::open(&path).unwrap().execute_batch(&format!("{columns} {status}")).unwrap();
    let f = fill_file(&path, &copy.history, &Wanted::default()).unwrap();
    assert_eq!(f.count("select MessageStatus from Events where Token = 102"), 129, "sent, not sending");
    let read = "select LastReadMessageToken from ChatInfo where Token = 7001";
    assert_eq!(f.count(read), 104, "the chat added is read");
    let id =
        "select LastReadMessageId = (select EventID from Events where Token = 104) from ChatInfo where Token = 7001";
    assert_eq!(f.count(id), 1, "the id of this numbering");
    // the profile had unread messages of its own there: its mark stays, and the added ones are told of
    assert_eq!(f.count("select LastReadMessageToken from ChatInfo where ChatID = 3"), 0);
    assert_eq!(f.done.unread, 1);
}

#[test]
fn a_copy_of_an_older_viber_is_taken_up_and_a_newer_one_refused() {
    let mut h = first();
    h.messages.push((10, 6, 0, 10, 2, 110, CALL, ""));
    let old = tempfile::tempdir().unwrap();
    let path = old.path().join("full69.db");
    // the full tables of 27.x: the translation needs them
    make(&path, true, &h);
    let newer = run(false, None, &first());
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile.db");
    make(&profile, true, &anew());
    let Err(e) = fill_file(&profile, &newer.history, &Wanted::default()) else { panic!("a newer copy was taken") };
    assert!(e.to_string().contains("update Viber first"), "{e}");
    let copy = crate::backup::history::build(&path, None, PHONE, NOW).unwrap();
    assert_eq!(copy.messages, 10);
    let f = fill(false, &anew(), &path, &Wanted::default());
    assert_eq!(f.texts(3)[..3], ["hi", "hello", "secret"]);
    assert_eq!(f.count("select count(*) from Events where MessageType = 80 and Token = 110"), 1, "the call");
}
