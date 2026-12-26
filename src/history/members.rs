//! The members of chats (spec 008): their roles, the contacts by MID (the service messages of Viber name
//! members by it), and the journal of members a backup copy keeps (spec 002 FR-029).

use std::collections::HashMap;

use super::Data;
use crate::base::error::Result;
use crate::base::sqlite;

/// A change of the members of a chat noticed by a backup copy: the contact, `joined` or `left`, when (ms).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberChange {
    pub contact: i64,
    pub change: String,
    pub ts: i64,
}

/// A service message of membership (spec 008 FR-009): when (ms), whether the owner sent it, its author, its
/// code, its `Body` (the MIDs of the members).
#[derive(Clone, Debug)]
pub struct Membership {
    pub ts: i64,
    pub outgoing: bool,
    pub author: Option<i64>,
    pub code: i64,
    pub body: String,
}

impl Data {
    /// The service messages of membership of `chat` (codes 66, 67, 69, 77), in time order.
    pub fn membership_messages(&self, chat: i64) -> Result<Vec<Membership>> {
        let q = format!(
            "select e.TimeStamp, e.Direction, e.ContactID, e.mtype, e.Body from {} e
              where e.ChatID = ?1 and e.mtype in (66, 67, 69, 77) order by e.TimeStamp, e.EventID",
            crate::viber::sql::messages(self.layout, None)
        );
        let mut st = self.con.prepare(&q)?;
        let mut rows = st.query([chat])?;
        let mut out = Vec::new();
        while let Some(r) = rows.next()? {
            out.push(Membership {
                ts: sqlite::json(r.get_ref(0)?).as_i64().unwrap_or(0),
                outgoing: sqlite::json(r.get_ref(1)?).as_i64() == Some(1),
                author: sqlite::json(r.get_ref(2)?).as_i64(),
                code: sqlite::json(r.get_ref(3)?).as_i64().unwrap_or(0),
                body: sqlite::text(r.get_ref(4)?),
            });
        }
        Ok(out)
    }

    /// The role code (`PGRole`) of every member of every chat: (chat, contact) -> code.
    pub fn roles(&self) -> Result<HashMap<(i64, i64), Option<i64>>> {
        let mut st = self.con.prepare(&crate::viber::sql::member_roles(&self.con)?)?;
        let mut rows = st.query([])?;
        let mut out = HashMap::new();
        while let Some(r) = rows.next()? {
            let (chat, contact) = (sqlite::json(r.get_ref(0)?).as_i64(), sqlite::json(r.get_ref(1)?).as_i64());
            if let (Some(chat), Some(contact)) = (chat, contact) {
                out.insert((chat, contact), sqlite::json(r.get_ref(2)?).as_i64());
            }
        }
        Ok(out)
    }

    /// The contacts by their `MID` and `EncryptedMID`.
    pub fn contacts_by_mid(&self) -> Result<HashMap<String, i64>> {
        let mut st = self.con.prepare(&crate::viber::merge::contacts(&self.con, "main")?)?;
        let mut rows = st.query([])?;
        let mut out = HashMap::new();
        while let Some(r) = rows.next()? {
            let Some(id) = sqlite::json(r.get_ref(0)?).as_i64() else { continue };
            for i in [1, 2] {
                let mid = sqlite::text(r.get_ref(i)?);
                if !mid.is_empty() {
                    out.entry(mid).or_insert(id);
                }
            }
        }
        Ok(out)
    }

    /// The changes of the members of `chat` a backup copy noticed, in time order; none elsewhere.
    pub fn noticed_members(&self, chat: i64) -> Result<Vec<MemberChange>> {
        let exists: i64 = self.con.query_row(
            "select count(*) from sqlite_master where type = 'table' and name = 'ViberdbMembers'",
            [],
            |r| r.get(0),
        )?;
        if exists == 0 {
            return Ok(Vec::new());
        }
        let mut st = self.con.prepare(
            "select ContactID, Change, Noticed from ViberdbMembers where ChatID = ?1 order by Noticed, rowid",
        )?;
        let rows =
            st.query_map([chat], |r| Ok(MemberChange { contact: r.get(0)?, change: r.get(1)?, ts: r.get(2)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
