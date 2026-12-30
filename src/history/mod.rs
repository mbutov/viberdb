//! Reading a decrypted (plain) copy of viber.db: contacts, chats, messages, search, following, files.
//! The tables of Viber are known only through `crate::viber`.

mod avatars;
mod chats;
mod contacts;
mod context;
mod files;
mod fold;
mod follow;
mod members;
mod message;
mod period;
mod phone;
mod record;
mod search;
mod stem;
mod time;

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::Connection;
use serde_json::Value;

pub use chats::{Chat, Named, choose};
pub use contacts::{Contact, Extras, Grep};
pub use context::Key;
pub use files::{Attachments, CopyFiles, Found};
pub use follow::{Batch, COLUMNS, Cursor, Follow, Noticed, Since, kind, merge, not_ahead, parse_cursor, parse_since};
pub use members::MemberChange;
pub use message::{Author, Hit, Query};
pub use period::Period;
pub use record::{Body, Call, DELETED_COLUMNS, Deleted, Deletion, Event, Message, deleted_by_owner, text_of};
pub use search::{Matcher, Mode};
pub use time::{parse_time, ts_local};

use crate::base::error::Result;
use crate::base::json::clean;
use crate::base::sqlite;
use crate::viber::schema::Layout;
use crate::viber::sql;

pub struct Data {
    pub con: Connection,
    pub contacts: Vec<Contact>,
    by_id: HashMap<i64, usize>,
    pub self_id: i64,
    /// The tables of the history: Viber 29.x or 27.x, the optional parts.
    layout: Layout,
    chats: OnceCell<Vec<Chat>>,
    /// Tokens of messages that were edited (an edit is a separate event naming the original).
    edited: OnceCell<HashSet<i64>>,
    /// The history of a backup copy: messages marked "deleted in Viber" (ViberdbDeleted, spec 002
    /// FR-023) by EventID, with the time it was noticed (ms) and for whom.
    deleted: HashMap<i64, (i64, String)>,
    /// the phones of people outside the owner's address book are shown (`--phones`, spec 005 FR-019)
    phones: bool,
}

impl Data {
    pub fn open(path: &Path, account_id: Option<&str>) -> Result<Data> {
        Data::on(sqlite::open_ro(path)?, account_id)
    }

    /// The history of an open connection.
    pub fn on(con: Connection, account_id: Option<&str>) -> Result<Data> {
        let mut contacts = Vec::new();
        let mut by_id = HashMap::new();
        {
            let mut st = con.prepare(sql::CONTACTS)?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
                let book_name = clean(&sqlite::text(r.get_ref(1)?));
                let client_name = clean(&sqlite::text(r.get_ref(2)?));
                let name = if book_name.is_empty() { client_name.clone() } else { book_name.clone() };
                let c = Contact { id, name, phone: sqlite::text(r.get_ref(3)?), book_name, client_name };
                match by_id.get(&id) {
                    Some(&i) => contacts[i] = c, // a repeated id replaces the earlier row
                    None => {
                        by_id.insert(id, contacts.len());
                        contacts.push(c);
                    }
                }
            }
        }
        let mut self_id = 1;
        if let Some(acc) = account_id {
            for c in &contacts {
                if c.phone.trim_start_matches('+') == acc {
                    self_id = c.id;
                }
            }
        }
        let layout = Layout::detect(&con)?;
        let deleted = message::deletion_marks(&con)?;
        Ok(Data {
            con,
            contacts,
            by_id,
            self_id,
            layout,
            chats: OnceCell::new(),
            edited: OnceCell::new(),
            deleted,
            phones: false,
        })
    }

    /// A fingerprint of what the history shows (SHA-256 over the rows of `sql::content`): the same while
    /// Viber changes only read marks, statuses and other columns no record shows (backup, #191).
    ///
    /// Without the chats of `skip` (spec 021: the chats the filter of a copy skips, so that their changes do not
    /// make the copy write); with none skipped, the fingerprint of every chat.
    pub fn content_fingerprint_without(&self, skip: &std::collections::HashSet<i64>) -> Result<String> {
        use sha2::{Digest, Sha256};
        let reactions = self.layout.generation == crate::viber::schema::Generation::V27 || self.layout.reactions_table;
        let mut h = Sha256::new();
        let without = if skip.is_empty() {
            String::new()
        } else {
            let mut ids: Vec<i64> = skip.iter().copied().collect();
            ids.sort_unstable();
            format!("not in ({})", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(", "))
        };
        // and what the merge of a backup tells chats and contacts apart by (tokens, kinds, MIDs)
        let mut queries = sql::content(self.layout, reactions.then_some(self.self_id), &without);
        let chats = crate::viber::merge::chats(&self.con, "main")?;
        let where_ = if without.is_empty() { String::new() } else { format!(" where ChatID {without}") };
        queries.push(format!("select * from ({chats}){where_}"));
        queries.push(format!(
            "select * from ({}) where {}",
            crate::viber::merge::contacts(&self.con, "main")?,
            sql::shown_contacts(self.layout)
        ));
        for query in queries {
            let mut st = self.con.prepare(&query)?;
            let columns = st.column_count();
            let mut rows = st.query([])?;
            // the sum of the hashes of the rows: the same in any order
            let (mut n, mut sum) = (0u64, [0u64; 4]);
            while let Some(r) = rows.next()? {
                let mut row = Sha256::new();
                for i in 0..columns {
                    row.update(sqlite::json(r.get_ref(i)?).to_string().as_bytes());
                    row.update([0x1f]);
                }
                n += 1;
                let row: [u8; 32] = row.finalize().into();
                for (s, part) in sum.iter_mut().zip(row.as_chunks::<8>().0) {
                    *s = s.wrapping_add(u64::from_be_bytes(*part));
                }
            }
            h.update(n.to_be_bytes());
            for s in sum {
                h.update(s.to_be_bytes());
            }
        }
        Ok(crate::base::hash::hex(&h.finalize()))
    }

    /// Whether the phones of people outside the owner's address book are shown (`--phones`); set before
    /// the history is read.
    pub fn with_phones(mut self, phones: bool) -> Data {
        self.phones = phones;
        self
    }

    /// The phone of a contact as the output shows it (FR-019): the owner's and those of the address book
    /// always, the others only with `--phones`.
    pub fn shown_phone<'a>(&self, c: &'a Contact) -> Option<&'a str> {
        (self.phones || c.id == self.self_id || c.in_book()).then_some(c.phone.as_str())
    }

    pub fn contact(&self, id: i64) -> Option<&Contact> {
        self.by_id.get(&id).map(|&i| &self.contacts[i])
    }

    /// The name of the contact `id` for a record: its phone when it has no name, `contact N` without one either.
    pub fn name_of(&self, id: i64) -> String {
        self.contact_name(&Value::from(id))
    }

    pub fn contact_name(&self, id: &Value) -> String {
        match id.as_i64().and_then(|i| self.contact(i)) {
            Some(c) if !c.name.is_empty() => c.name.clone(),
            Some(c) => self.shown_phone(c).map_or_else(|| format!("contact {}", c.id), str::to_string),
            None => String::new(),
        }
    }
}

#[cfg(test)]
pub mod fixtures {
    //! A small plain database in the Viber 29.x layout (message fields in Events).
    use super::*;

    pub const T0: i64 = 1765000000000;

    /// Contacts 1 (owner) and 2 (Alice), direct chat 10 between them; messages are
    /// (body, info JSON or None, payload path) tuples, one minute apart, all incoming.
    pub fn make_db(path: &Path, messages: &[(&str, Option<Value>, Option<&str>)]) {
        let con = Connection::open(path).unwrap();
        con.execute_batch(
            "create table Contact(ContactID INT, Name TEXT, ClientName TEXT, Number TEXT);
             create table ChatRelation(ChatID INT, ContactID INT);
             create table ChatInfo(ChatID INT, Name TEXT);
             create table Events(EventID INT, TimeStamp INT, Direction INT, ChatID INT, ContactID INT, Token INT,
                                 MessageType INT, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT);
             insert into Contact values (1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002');
             insert into ChatRelation values (10, 1), (10, 2);
             insert into ChatInfo values (10, '');",
        )
        .unwrap();
        for (i, (body, info, payload)) in messages.iter().enumerate() {
            let i = i64::try_from(i).unwrap();
            con.execute(
                "insert into Events values (?, ?, 0, 10, 2, ?, ?, ?, ?, ?, '')",
                rusqlite::params![
                    i + 1,
                    T0 + i * 60000,
                    1000 + i,
                    if payload.is_some() { 11 } else { 1 },
                    body,
                    info.as_ref().map(std::string::ToString::to_string),
                    payload.unwrap_or(""),
                ],
            )
            .unwrap();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fixtures::make_db;
    use super::*;
    use crate::base::json::field;
    use serde_json::json;

    fn found(data: &Data, text: &str) -> Vec<String> {
        let mut out = Vec::new();
        let m = Matcher::substring(text, false);
        data.messages(&Query { matcher: Some(&m), ..Default::default() }, |m| {
            out.push(m.json()["text"].as_str().unwrap_or("").to_string());
            Ok(())
        })
        .unwrap();
        out.sort();
        out
    }

    #[test]
    fn search_is_case_insensitive_beyond_ascii_and_literal() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        let texts = ["Привет, как дела?", "ПРИВЕТ", "hello", "a_b", "axb", "100%", "1000"];
        make_db(&db, &texts.iter().map(|t| (*t, None, None)).collect::<Vec<_>>());
        let data = Data::open(&db, None).unwrap();
        assert_eq!(found(&data, "привет"), ["ПРИВЕТ", "Привет, как дела?"]);
        assert_eq!(found(&data, "HELLO"), ["hello"]);
        assert_eq!(found(&data, "a_b"), ["a_b"]);
        assert_eq!(found(&data, "100%"), ["100%"]);
    }

    #[test]
    fn search_in_metadata_fields_not_keys() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make_db(
            &db,
            &[
                ("", Some(json!({"fileInfo": {"FileName": "Report.pdf", "FileHash": "x"}})), Some("/x/Report.pdf")),
                ("see this", Some(json!({"quote": {"text": "the report is late"}})), None),
                ("", Some(json!({"Name": "Иван", "PhoneNumber": "+375291112233"})), None),
            ],
        );
        let data = Data::open(&db, None).unwrap();
        let found = |text: &str, meta: bool| {
            let mut n = 0;
            let m = Matcher::substring(text, meta);
            data.messages(&Query { matcher: Some(&m), ..Default::default() }, |_| {
                n += 1;
                Ok(())
            })
            .unwrap();
            n
        };
        assert_eq!(found("report", false), 1); // the file name, not the quote of a reply
        assert_eq!(found("иван", false), 1);
        assert_eq!(found("291112233", false), 1);
        assert_eq!(found("fileinfo", false), 0); // JSON keys do not match
        assert_eq!(found("fileinfo", true), 1);
        assert_eq!(found("report", true), 2);
    }

    #[test]
    fn same_time_messages_keep_one_order() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        make_db(&db, &[("first", None, None), ("second", None, None), ("third", None, None)]);
        // all three at the same millisecond, written in an order the table does not keep
        let con = Connection::open(&db).unwrap();
        con.execute_batch(
            "update Events set TimeStamp = 1765000000000; create index e_rev on Events(TimeStamp, EventID desc);",
        )
        .unwrap();
        drop(con);
        let data = Data::open(&db, None).unwrap();
        let texts = |q: &Query| {
            let mut v = Vec::new();
            data.messages(q, |m| {
                v.push(m.json()["text"].as_str().unwrap_or("").to_string());
                Ok(())
            })
            .unwrap();
            v
        };
        assert_eq!(texts(&Query::default()), ["first", "second", "third"]);
        let last = Query { limit: Some(1), newest_first: true, ..Default::default() };
        assert_eq!(texts(&last), ["third"], "--last 1 is the last of the full output");
    }

    /// FR-020: the key of Info, the bit of the message flag, the client flag of an own message; null when
    /// Viber erased the content.
    #[test]
    fn forwarded_by_any_mark() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        let fwd = json!({"generalFwdInfo": {"forwardCount": 1}});
        let texts = ["plain", "by info", "by flag", "own, client flag", "incoming, client flag", "erased"];
        let infos = [None, Some(fwd), None, None, None, None];
        make_db(&db, &texts.iter().zip(infos).map(|(t, i)| (*t, i, None)).collect::<Vec<_>>());
        let con = Connection::open(&db).unwrap();
        con.execute_batch(
            "alter table Events add column MessageFlag INTEGER; alter table Events add column ClientFlag INTEGER;
             update Events set MessageFlag = 8388608 where EventID = 3;
             update Events set ClientFlag = 4, Direction = 1 where EventID = 4;
             update Events set ClientFlag = 4 where EventID = 5;
             update Events set MessageType = 72, MessageFlag = 8388608 where EventID = 6;",
        )
        .unwrap();
        drop(con);
        let data = Data::open(&db, None).unwrap();
        let mut got = Vec::new();
        data.messages(&Query::default(), |m| {
            got.push(m.json()["forwarded"].clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(got, [json!(false), json!(true), json!(true), json!(true), json!(false), json!(null)]);
    }

    #[test]
    fn message_record() {
        let d = tempfile::tempdir().unwrap();
        // characters that break a file: URI; "?" is not allowed in Windows file names
        let db = d.path().join(if cfg!(windows) { "my #1 100%.db" } else { "my #1? 100%.db" });
        make_db(
            &db,
            &[(
                "",
                Some(json!({"fileInfo": {"FileName": "a.jpg", "FileHash": "%%%", "FileSize": 3}})),
                Some("/x/a.jpg"),
            )],
        );
        let data = Data::open(&db, Some("375000000001")).unwrap();
        let mut got = Vec::new();
        data.messages(&Query::default(), |m| {
            got.push(m.json());
            Ok(())
        })
        .unwrap();
        let keys: Vec<&str> = got[0].keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            [
                "time",
                "ts",
                "chat_id",
                "chat",
                "outgoing",
                "sender",
                "sender_phone",
                "sender_id",
                "type",
                "text",
                "token",
                "reply_to",
                "reply_text",
                "file_name",
                "file_size",
                "file_md5",
                "payload_path",
                "thumbnail_path",
                "edited",
                "forwarded"
            ]
        );
        let m = &got[0];
        assert_eq!((field(m, "type"), field(m, "file_name"), field(m, "file_md5")), ("file", "a.jpg", ""));
        assert_eq!((field(m, "sender"), field(m, "chat")), ("Alice", "Alice"));
        assert_eq!(m["file_size"], json!(3));
    }
}

#[cfg(test)]
mod schema_tests;
