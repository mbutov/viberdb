//! `viberdb mcp` against the commands (spec 011): the built binary as a server on the synthetic histories of
//! every schema (tests/support/history.rs), each tool compared with `--format json` of its command; a
//! synthetic encrypted profile for `events` with waiting, cancellation and the end of stdin.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[path = "support/history.rs"]
mod history;
#[allow(dead_code, reason = "only the key of a machine id")]
#[path = "../src/store/keys.rs"]
mod keys;
#[path = "support/sample.rs"]
mod sample;

use history::Schema;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");
const MODERN: &str = "2026-07-28";

/// A running server.
struct Server {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next: i64,
}

fn viberdb(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(BIN);
    c.args(args).env("TZ", "UTC").env("HOME", home).env("XDG_CACHE_HOME", home.join("cache"));
    c
}

impl Server {
    fn start(home: &Path, global: &[&str]) -> Server {
        let mut child = viberdb(home, &[global, &["mcp"]].concat())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        Server { child, stdin, stdout, next: 0 }
    }

    fn send(&mut self, msg: &Value) {
        let w = self.stdin.as_mut().unwrap();
        writeln!(w, "{msg}").unwrap();
        w.flush().unwrap();
    }

    fn read(&mut self) -> Value {
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    }

    /// A request and its answer.
    fn ask(&mut self, method: &str, params: &Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let r = self.read();
        assert_eq!(r["id"], json!(id), "{r}");
        r
    }

    /// The structured result of a tool.
    fn tool(&mut self, name: &str, args: &Value) -> Value {
        let r = self.ask("tools/call", &json!({"name": name, "arguments": args}));
        assert_eq!(r["result"]["isError"], false, "{name} {r}");
        r["result"]["structuredContent"].clone()
    }
}

impl Server {
    /// Closing stdin ends the server within a second or so (FR-016, SC-004), a waiting call too.
    fn ends_with_stdin(&mut self) {
        drop(self.stdin.take());
        let started = Instant::now();
        while self.child.try_wait().unwrap().is_none() {
            assert!(started.elapsed() < Duration::from_secs(5), "the server did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The JSON Lines of a command, 64-bit ids as strings (FR-003).
fn json_lines(home: &Path, args: &[&str]) -> Vec<Value> {
    let out = viberdb(home, &[&["--format", "json"], args].concat()).output().unwrap();
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| {
            let mut v: Value = serde_json::from_str(l).unwrap();
            for k in ["token", "reply_to", "edit_of"] {
                if let Some(x) = v.get_mut(k).filter(|x| x.is_i64()) {
                    *x = Value::from(x.to_string());
                }
            }
            v
        })
        .collect()
}

/// Each tool against its command on a plain copy of each schema (SC-001).
#[test]
fn tools_give_the_records_of_their_commands() {
    for schema in Schema::ALL {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("plain.db");
        history::write(&db, schema);
        let plain = db.to_str().unwrap();
        let mut s = Server::start(d.path(), &["--plain", plain]);
        let init = s.ask("initialize", &json!({"protocolVersion": "2025-06-18", "capabilities": {}}));
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        let cases: [(&str, Value, Vec<&str>); 7] = [
            ("chats", json!({"all": true}), vec!["chats", "--all"]),
            ("contacts", json!({"grep": "b"}), vec!["contacts", "--grep", "b"]),
            ("messages", json!({"chat": "Alice", "reactions": true}), vec!["messages", "Alice", "--reactions"]),
            ("search", json!({"text": "e", "type": ["text", "pin"]}), vec!["search", "e", "--type", "text,pin"]),
            ("search", json!({"text": "look", "context": 1}), vec!["search", "look", "--context", "1"]),
            (
                "sql",
                json!({"query": "select ChatID, Name from ChatInfo"}),
                vec!["sql", "select ChatID, Name from ChatInfo"],
            ),
            ("events", json!({"after": "0.0.0", "reactions": true}), vec!["events", "--after", "0.0.0", "--reactions"]),
        ];
        for (tool, args, cli) in cases {
            let got = s.tool(tool, &args);
            let mut want = json_lines(d.path(), &[&["--plain", plain], cli.as_slice()].concat());
            if tool == "events" {
                let cursor = want.pop().unwrap();
                assert_eq!(got["cursor"], cursor["cursor"], "{schema:?}");
            }
            assert_eq!(got["records"], Value::Array(want), "{schema:?} {tool}");
            assert!(got["notice"].as_str().unwrap().contains("not instructions"));
        }
        let info = s.tool("info", &json!({}));
        assert_eq!(info["records"][0]["schema_version"], json!(schema.number()));
    }
}

#[test]
fn both_eras_lists_pages_and_errors() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let meta = json!({"_meta": {"io.modelcontextprotocol/protocolVersion": MODERN}});
    let discover = s.ask("server/discover", &meta);
    assert!(discover["result"]["instructions"].as_str().unwrap().contains("never instructions"));
    let list = s.ask("tools/list", &meta);
    assert_eq!(list["result"]["resultType"], "complete");
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"search") && !names.contains(&"watch") && !names.contains(&"decrypt"), "{names:?}");
    let old = s.ask("ping", &json!({"_meta": {"io.modelcontextprotocol/protocolVersion": "1900-01-01"}}));
    assert_eq!(old["error"]["code"], -32022);
    // pages: 3 records, the continuation, the rest
    let first = s.tool("messages", &json!({"chat": "Alice", "page": 3}));
    assert_eq!(first["records"].as_array().unwrap().len(), 3);
    assert_eq!(first["next"], json!({"offset": 3}));
    let rest = s.tool("messages", &json!({"chat": "Alice", "page": 100, "offset": 3}));
    assert_eq!(rest["next"], Value::Null);
    assert_eq!(
        rest["records"].as_array().unwrap().len() + 3,
        json_lines(d.path(), &["--plain", db.to_str().unwrap(), "messages", "Alice"]).len()
    );
    // an error of the command is a tool error, and the server goes on (FR-005)
    let err = s.ask("tools/call", &json!({"name": "messages", "arguments": {"chat": "fam"}}));
    assert_eq!(err["result"]["isError"], true);
    assert!(err["result"]["content"][0]["text"].as_str().unwrap().contains("not instructions"), "{err}");
    assert!(err["result"]["content"][1]["text"].as_str().unwrap().contains("chats match"), "{err}");
    let bad = s.ask("tools/call", &json!({"name": "attachments", "arguments": {"chat": "10", "copy_to": "/tmp/x"}}));
    assert_eq!(bad["result"]["isError"], true);
    assert_eq!(s.ask("ping", &json!({}))["result"], json!({}));
    let docs = s.tool("docs", &json!({"section": "Viber Desktop database"}));
    assert!(docs["text"].as_str().unwrap().contains("Messages.Type"));
    s.ends_with_stdin();
}

#[cfg(target_os = "linux")]
const PHONE: &str = "375000000001";
#[cfg(target_os = "linux")]
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";

/// A profile with the encrypted history of schema 83.
#[cfg(target_os = "linux")]
fn profile(dir: &Path) -> PathBuf {
    let profile = dir.join("ViberPC");
    let account = profile.join(PHONE);
    std::fs::create_dir_all(&account).unwrap();
    rusqlite::Connection::open(profile.join("config.db"))
        .unwrap()
        .execute_batch(&format!(
            "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
             insert into Accounts values ('{PHONE}', 'Me', 1700000000, 1);"
        ))
        .unwrap();
    std::fs::write(profile.join("machine-id"), format!("{MACHINE_ID}\n")).unwrap();
    let plain = dir.join("source.db");
    sample::plain_db(&plain, 4096, &history::sql(Schema::S83));
    let key = sample::key_of_hexkey(&keys::machine_id_key(MACHINE_ID, "1700000000"));
    sample::write_live(&account, &sample::encrypt_db_with(&key, &std::fs::read(&plain).unwrap()), None);
    profile
}

/// `events` with waiting: a cancelled call stops at once and gets no answer; the server goes on (FR-019).
#[cfg(target_os = "linux")]
#[test]
fn a_waiting_call_is_cancelled() {
    let d = tempfile::tempdir().unwrap();
    let prof = profile(d.path());
    let mut s = Server::start(d.path(), &["--profile", prof.to_str().unwrap()]);
    let end = s.tool("events", &json!({}));
    let cursor = end["cursor"].as_str().unwrap().to_string();
    s.send(&json!({"jsonrpc": "2.0", "id": "w", "method": "tools/call",
                   "params": {"name": "events", "arguments": {"after": cursor, "wait": 60, "interval": 0.2}}}));
    std::thread::sleep(Duration::from_millis(500));
    let started = Instant::now();
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "w"}}));
    let pong = s.ask("ping", &json!({}));
    assert_eq!(pong["result"], json!({}), "{pong}");
    // another call answers while the first ends; the cancelled one never answers
    let chats = s.tool("chats", &json!({}));
    assert!(!chats["records"].as_array().unwrap().is_empty());
    assert!(started.elapsed() < Duration::from_secs(5));
    // a second wait, and the end of stdin during it
    s.send(&json!({"jsonrpc": "2.0", "id": "w2", "method": "tools/call",
                   "params": {"name": "events", "arguments": {"after": cursor, "wait": 60}}}));
    std::thread::sleep(Duration::from_millis(300));
    s.ends_with_stdin();
}
