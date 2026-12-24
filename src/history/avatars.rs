//! Avatars of a profile (spec 002 FR-028, 003 FR-017): the file of a contact is `<account>/Avatars/<DownloadID>`,
//! the picture of a chat `<account>/Icons/<IconID>.jpg` (checked on live profiles 2026-12-23).

use std::path::{Path, PathBuf};

use super::Data;
use crate::base::error::Result;
use crate::base::sqlite;
use crate::viber::schema::has_column;
use crate::viber::sql::AVATARS;

/// A name from the database that may be used as a file name: no separators, not hidden.
fn safe_name(s: &str) -> bool {
    !s.is_empty() && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
}

impl Data {
    /// The avatar files of the contacts and chats in the account directory `account_dir`, by key
    /// `contact-<id>` or `chat-<id>`; only files that exist.
    pub fn avatar_files(&self, account_dir: &Path) -> Result<Vec<(String, PathBuf)>> {
        let mut out = Vec::new();
        let [contacts, chats] = AVATARS;
        for ((what, table, id_col, name_col), folder, suffix) in [(contacts, "Avatars", ""), (chats, "Icons", ".jpg")] {
            if !has_column(&self.con, "main", table, name_col)? {
                continue;
            }
            let mut st = self.con.prepare(&format!(
                "select {id_col}, {name_col} from {table} where coalesce({name_col}, '') <> '' order by {id_col}"
            ))?;
            let mut rows = st.query([])?;
            while let Some(r) = rows.next()? {
                let (Some(id), name) = (sqlite::json(r.get_ref(0)?).as_i64(), sqlite::text(r.get_ref(1)?)) else {
                    continue;
                };
                let file = account_dir.join(folder).join(format!("{name}{suffix}"));
                if safe_name(&name) && file.is_file() {
                    out.push((format!("{what}-{id}"), file));
                }
            }
        }
        Ok(out)
    }
}
