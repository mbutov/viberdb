//! A history of the copy written anew without the chosen messages: no byte of their texts stays in it.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::Choice;
use crate::backup::history;
use crate::base::error::{IoContext, Result};
use crate::viber::merge as sql;
use crate::viber::schema::{Generation, has_column};

/// `path` without the messages of `c`, and without its emptied chats, written as `to` (a new file; `path` stays
/// as it was). How many replies and pins lost the text of a chosen message.
pub(super) fn rewrite(path: &Path, to: &Path, c: &Choice) -> Result<usize> {
    fs::copy(path, to).at(to)?;
    crate::base::paths::chmod(to, 0o600).at(to)?;
    let con = Connection::open(to)?;
    // the temporary files of SQLite would hold the texts outside the copy
    con.execute_batch(
        "PRAGMA temp_store = MEMORY; PRAGMA foreign_keys = OFF; PRAGMA recursive_triggers = OFF;
         PRAGMA secure_delete = ON; BEGIN",
    )?;
    con.execute_batch(sql::GONE)?;
    {
        let mut add = con.prepare("insert or ignore into temp.Gone values (?1, ?2)")?;
        for (id, token) in &c.gone {
            add.execute([id, token])?;
        }
    }
    let generation = Generation::of(&con, "main")?;
    for q in sql::forget_messages(&con, generation)? {
        con.execute(&q, [])?;
    }
    let mut quotes = 0;
    for q in sql::forget_quotes(generation) {
        quotes += con.execute(&q, [])?;
    }
    for table in ["ViberdbDeleted", "ViberdbOrigin"] {
        // a database kept aside as Viber had it has no tables of viberdb
        if has_column(&con, "main", table, "EventID")? {
            con.execute(&format!("delete from main.{table} where EventID in (select EventID from temp.Gone)"), [])?;
        }
    }
    for q in sql::forget_sides(&con)? {
        con.execute_batch(&q)?;
    }
    history::remove_chats(&con, &c.emptied)?;
    con.execute_batch("COMMIT; VACUUM")?;
    Ok(quotes)
}

/// A name next to `path` no file has: a rewritten older history gets a new name, so that the manifest names a
/// whole file whenever the run is interrupted.
pub(super) fn free_name(path: &Path) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (1..).map(|n| path.with_file_name(format!("{stem}-{n}.db"))).find(|p| !p.exists()).unwrap_or_default()
}
