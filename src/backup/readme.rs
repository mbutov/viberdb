//! The description `<DIR>/README.txt` of a backup copy, for people who find the directory (spec 002 SC-007).

use std::fs;
use std::path::Path;

use super::manifest;
use crate::base::error::Result;
use crate::viber::readme;

/// The description in DIR.
pub const README: &str = "README.txt";

/// Writes README.txt when its text differs; returns the bytes written.
pub fn write(dir: &Path) -> Result<u64> {
    let path = dir.join(README);
    let text = description();
    if fs::read_to_string(&path).is_ok_and(|t| t == text) {
        return Ok(0);
    }
    manifest::write_private(dir, README, text.as_bytes())?;
    Ok(text.len() as u64)
}

/// The description of the copy for people who find the directory (SC-007); its lines that name Viber's
/// tables come from `viber::readme`.
fn description() -> String {
    format!(
        "\
viberdb backup of Viber Desktop history
=======================================

This directory is a backup copy made by viberdb (https://mbutov.github.io/viberdb/).
The history is NOT encrypted: keep the directory private.

* viberdb-backup.json - the manifest: accounts, when the copy was updated, from which
  machine and Viber version, every file of the copy with its size and MD5.
* <phone>/history-<N>.db - the history of one account: an ordinary SQLite database.
  The manifest names the current file (\"history\"); there is one unless a run was
  interrupted. Open it with any SQLite program (sqlite3, DB Browser for SQLite), no key
  or password is needed. Tables: see https://mbutov.github.io/viberdb/schema/
  {deleted}
* <phone>/files/ - files and thumbnails of messages, named <date-time UTC>_<token>.
  The original names are in the manifest.
* <phone>/avatars/ - pictures of contacts and chats.
* <phone>/previous/ - the history as it was before Viber changed the database schema.

With viberdb:

    viberdb --backup DIR chats
    viberdb --backup DIR messages \"<chat>\" --last 50
    viberdb --backup DIR search \"<text>\"
    viberdb --backup DIR attachments \"<chat>\" --copy-to ./files
    viberdb backup --check DIR

Without viberdb: sqlite3 <phone>/history-<N>.db, for example
{query}


Резервная копия истории Viber Desktop (viberdb)
==============================================

Этот каталог - резервная копия, сделанная viberdb (https://mbutov.github.io/viberdb/ru/).
История НЕ зашифрована: храните каталог так, чтобы его видели только вы.

* viberdb-backup.json - опись: аккаунты, когда обновлялась копия, с какой машины и
  версии Viber, каждый файл копии с размером и MD5.
* <телефон>/history-<N>.db - история одного аккаунта: обычная база SQLite. Текущий файл
  назван в описи (\"history\"); он один, если запуск не прерывался. Открывается любой
  программой для SQLite (sqlite3, DB Browser for SQLite) без ключа и пароля. Таблицы:
  https://mbutov.github.io/viberdb/ru/schema/
  Сообщения, удалённые в Viber, остаются и отмечены в таблице ViberdbDeleted.
* <телефон>/files/ - файлы и миниатюры сообщений, имя - <дата-время UTC>_<токен>.
  Исходные имена - в описи.
* <телефон>/avatars/ - картинки контактов и чатов.
* <телефон>/previous/ - история до того, как Viber сменил схему базы.

С viberdb - команды выше (viberdb --backup DIR ...). Без viberdb - sqlite3 и запрос выше.
",
        deleted = readme::DELETED,
        query = readme::QUERY
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readme_is_written_once() {
        let d = tempfile::tempdir().unwrap();
        assert!(write(d.path()).unwrap() > 0);
        assert_eq!(write(d.path()).unwrap(), 0);
        let names: Vec<_> = fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["README.txt"], "no temporary files stay");
    }

    #[test]
    fn the_readme_is_the_same_text() {
        use sha2::{Digest, Sha256};
        // the README.txt of every copy made so far (3159 bytes): a change rewrites the file in every copy
        let text = description();
        assert_eq!(text.len(), 3159);
        let sha = crate::base::hash::hex(&Sha256::digest(text.as_bytes()));
        assert_eq!(sha, "ca9cea9f469d4084283c10e9dc29d7a27a4573346832d9027b4242326bbbe9d0");
    }
}
