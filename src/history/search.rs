//! Search in the text and the metadata of messages: SQL functions that fold case beyond ASCII.

use rusqlite::Connection;
use rusqlite::functions::FunctionFlags;
use rusqlite::types::ValueRef;
use serde_json::Value;

use crate::base::error::Result;
use crate::base::sqlite;

/// Adds `vdb_contains(text, needle)` and `vdb_info_contains(info, needle)` to a connection.
pub(super) fn register(con: &Connection) -> Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    con.create_scalar_function("vdb_info_contains", 2, flags, |ctx| {
        let needle = sqlite::text(ctx.get_raw(1));
        Ok(info_contains(ctx.get_raw(0), &needle))
    })?;
    con.create_scalar_function("vdb_contains", 2, flags, |ctx| {
        let needle = sqlite::text(ctx.get_raw(1));
        Ok(contains(ctx.get_raw(0), &needle))
    })?;
    Ok(())
}

/// Case-insensitive substring test for any script; SQLite LIKE folds ASCII only.
fn contains(haystack: ValueRef<'_>, needle: &str) -> bool {
    match haystack {
        ValueRef::Null => false,
        other => sqlite::text(other).to_lowercase().contains(needle),
    }
}

/// Fields of Info (the JSON metadata of a message) that hold text a person would search for:
/// file names, link previews, shared contacts, pins, invitations. The quoted text of a reply is
/// left out: it belongs to the other message, which is found by itself.
const INFO_TEXT: [&[&str]; 11] = [
    &["fileInfo", "FileName"],
    &["Text"],
    &["Title"],
    &["URL"],
    &["Name"],
    &["PhoneNumber"],
    &["pin", "text"],
    &["groupReferralInfo", "groupName"],
    &["inviteCommunityInfo", "communityName"],
    &["inviteCommunityInfo", "communityDescription"],
    &["chatReferralInfo", "name"],
];

/// Whether one of the INFO_TEXT fields of a message contains the (lowercase) needle.
fn info_contains(info: ValueRef<'_>, needle: &str) -> bool {
    let ValueRef::Text(raw) = info else { return false };
    let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(raw) else { return false };
    INFO_TEXT.iter().any(|path| {
        let mut v = m.get(path[0]);
        for key in &path[1..] {
            v = v.and_then(|x| x.get(*key));
        }
        v.and_then(Value::as_str).is_some_and(|s| s.to_lowercase().contains(needle))
    })
}
