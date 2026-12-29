//! The messages of a history as the merge compares them, and how many there are.

use std::collections::HashSet;

use rusqlite::Connection;

use super::count_of;
use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::merge as sql;
use crate::viber::schema::Generation;

/// A message as the history compares it.
#[derive(Clone, Debug)]
pub(super) struct Msg {
    pub(super) id: i64,
    pub(super) token: i64,
    pub(super) chat: i64,
    pub(super) ts: i64,
    pub(super) direction: i64,
    pub(super) code: Option<i64>,
    /// an edit: the token of the message it changes
    pub(super) edit_of: Option<i64>,
}

impl Msg {
    /// Messages are the same by token; without one by chat, time and direction (spec 012 FR-003).
    pub(super) fn key(&self, chat: i64) -> Key {
        if self.token != 0 { Key::Token(self.token) } else { Key::Place(chat, self.ts, self.direction) }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) enum Key {
    Token(i64),
    Place(i64, i64, i64),
}

pub(super) fn load_messages(con: &Connection, layout: Generation, db: &str) -> Result<Vec<Msg>> {
    let mut st = con.prepare(&sql::messages(con, layout, db)?)?;
    let mut rows = st.query([])?;
    let mut out = Vec::new();
    while let Some(r) = rows.next()? {
        let int = |i: usize| -> rusqlite::Result<Option<i64>> { Ok(sqlite::json(r.get_ref(i)?).as_i64()) };
        out.push(Msg {
            id: int(0)?.unwrap_or(0),
            token: int(1)?.unwrap_or(0),
            chat: int(2)?.unwrap_or(0),
            ts: int(3)?.unwrap_or(0),
            direction: int(4)?.unwrap_or(0),
            code: int(5)?,
            edit_of: int(6)?,
        });
    }
    Ok(out)
}

/// The tokens of messages: an edit of one of them is not a message of its own.
pub(super) struct Tokens(HashSet<i64>);

impl Tokens {
    pub(super) fn of<'a>(messages: impl Iterator<Item = &'a Msg>) -> Tokens {
        Tokens(messages.map(|m| m.token).filter(|&t| t != 0).collect())
    }

    /// Whether the reading shows `m`: not an edit whose original is there (it shows the new text).
    pub(super) fn shows(&self, m: &Msg) -> bool {
        m.edit_of.is_none_or(|t| !self.0.contains(&t))
    }
}

/// How many messages the history `db` has, as the commands count them.
pub(super) fn count_messages(con: &Connection, db: &str) -> Result<i64> {
    let all = load_messages(con, Generation::of(con, db)?, db)?;
    let tokens = Tokens::of(all.iter());
    Ok(count_of(all.iter().filter(|m| tokens.shows(m)).count()))
}
