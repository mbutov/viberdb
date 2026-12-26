//! `links` (spec 010 FR-007 - FR-010) on the synthetic histories of 27.x and 29.x: the link message of the
//! fixtures (message 4, Alice, https://example.org/a) and addresses in texts, the same on both schemas.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

#[path = "support/history.rs"]
mod history;

use history::{Schema, T0};

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// Bob writes two addresses in the group Family (one of them on a subdomain of the site of the preview), the
/// owner one to Alice.
const TEXTS: [(i64, i64, i64, i64, i64, &str); 2] = [
    (70, 200, 0, 20, 3, "see https://www.github.com/viber and http://m.example.org/b."),
    (71, 210, 1, 10, 1, "(https://example.org/a)"),
];

fn write(dir: &Path, schema: Schema) -> PathBuf {
    let path = dir.join(format!("{schema:?}.db"));
    let mut sql = history::sql(schema);
    for (id, minute, out, chat, contact, body) in TEXTS {
        let (ts, token) = (T0 + minute * 60000, 3000 + id);
        sql.push_str(&if schema.is_27() {
            format!(
                "insert into Events values ({id}, {ts}, {out}, 0, {chat}, {contact}, {token});
                 insert into Messages(EventID, Type, Body, Info, PayloadPath, ThumbnailPath, Flag)
                 values ({id}, 1, '{body}', null, '', '', 0);\n"
            )
        } else {
            format!(
                "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body)
                 values ({id}, {ts}, {out}, {chat}, {contact}, {token}, 1, '{body}');\n"
            )
        });
    }
    rusqlite::Connection::open(&path).unwrap().execute_batch(&sql).unwrap();
    path
}

fn links(db: &Path, args: &[&str]) -> Vec<Value> {
    let r = Command::new(BIN)
        .args(
            [&["--plain", db.to_str().unwrap(), "--account", history::OWNER, "--format", "json", "links"], args]
                .concat(),
        )
        .env("VIBERDB_NO_UPDATE_CHECK", "1")
        .output()
        .unwrap();
    assert!(r.status.success(), "{args:?}: {}", String::from_utf8_lossy(&r.stderr));
    String::from_utf8(r.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

fn urls(records: &[Value]) -> Vec<&str> {
    records.iter().map(|r| r["url"].as_str().unwrap()).collect()
}

#[test]
fn links_of_messages_and_texts_on_27_and_29() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (write(dir.path(), Schema::S69), write(dir.path(), Schema::S83));
    let all = links(&old, &[]);
    assert_eq!(all, links(&new, &[]), "the same on both schemas");
    assert_eq!(
        urls(&all),
        ["https://example.org/a", "https://www.github.com/viber", "http://m.example.org/b", "https://example.org/a"],
        "newest first; the link message last"
    );
    let preview = all.last().unwrap();
    assert_eq!((preview["title"].as_str(), preview["domain"].as_str()), (Some("Example page"), Some("example.org")));
    assert!(all[0]["title"].is_null(), "an address of a text has no title");
    assert_eq!(all[1]["domain"].as_str(), Some("github.com"), "without www.");

    assert_eq!(urls(&links(&old, &["--domain", "example.org"])).len(), 3, "the site and its subdomains");
    assert_eq!(urls(&links(&old, &["--from", "Bobby"])), ["https://www.github.com/viber", "http://m.example.org/b"]);
    assert_eq!(
        urls(&links(&old, &["Family"])),
        ["https://www.github.com/viber", "http://m.example.org/b"],
        "time order"
    );
    let sites: Vec<(String, i64)> = links(&new, &["--summary"])
        .iter()
        .map(|r| (r["domain"].as_str().unwrap().to_string(), r["links"].as_i64().unwrap()))
        .collect();
    assert_eq!(
        sites,
        [("example.org".to_string(), 2), ("github.com".to_string(), 1), ("m.example.org".to_string(), 1)]
    );
}
