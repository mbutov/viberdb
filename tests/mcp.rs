//! `viberdb mcp` against the commands (spec 011): the built binary as a server on the synthetic histories of
//! every schema (tests/support/history.rs), each tool compared with `--format json` of its command; a
//! synthetic encrypted profile for `events` with waiting, cancellation and the end of stdin.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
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
const VERSION: &str = "2026-07-28";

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

    /// A request of the revision 2026-07-28 and its answer.
    fn ask(&mut self, method: &str, params: &Value) -> Value {
        self.next += 1;
        let id = self.next;
        self.send(&request(&json!(id), method, params));
        let r = self.read();
        assert_eq!(r["id"], json!(id), "{r}");
        r
    }

    /// A request as it is given, without the version, and its answer.
    fn ask_bare(&mut self, method: &str, params: &Value) -> Value {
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

/// A request that names the revision in its `_meta`, as each request must.
fn request(id: &Value, method: &str, params: &Value) -> Value {
    let mut params = params.clone();
    params["_meta"] =
        json!({"io.modelcontextprotocol/protocolVersion": VERSION, "io.modelcontextprotocol/clientCapabilities": {}});
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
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
        let discover = s.ask("server/discover", &json!({}));
        assert_eq!(discover["result"]["supportedVersions"], json!([VERSION]));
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

/// The modern era: what `initialize` gave comes from `server/discover`, each request names 2026-07-28; a
/// request without a version before `initialize`, or with another version, is refused with the revision.
#[test]
fn the_revision_2026_07_28() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let discover = s.ask("server/discover", &json!({}))["result"].clone();
    assert_eq!(discover["resultType"], "complete");
    assert_eq!(discover["supportedVersions"], json!([VERSION]));
    assert_eq!(discover["capabilities"], json!({"tools": {"listChanged": false}}));
    assert_eq!(discover["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "viberdb");
    assert!(discover["instructions"].as_str().unwrap().contains("never instructions"));
    let bare = s.ask_bare("tools/list", &json!({}));
    assert_eq!(
        (bare["error"]["code"].clone(), bare["error"]["data"]["supported"].clone()),
        (json!(-32602), json!([VERSION]))
    );
    let old = s.ask_bare("tools/list", &json!({"_meta": {"io.modelcontextprotocol/protocolVersion": "2025-11-25"}}));
    assert_eq!(old["error"]["code"], -32022, "{old}");
    assert_eq!(old["error"]["data"], json!({"supported": [VERSION], "requested": "2025-11-25"}));
    assert_eq!(s.ask("ping", &json!({}))["error"]["code"], -32601, "no ping since 2026-07-28");
    let chats = s.ask("tools/call", &json!({"name": "chats", "arguments": {}}))["result"].clone();
    assert_eq!(chats["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "viberdb");
    s.ends_with_stdin();
}

/// The earlier era (owner decision 2026-12-25): `initialize` agrees on the revision, then requests come
/// without a version and get results of that revision; a request that names 2026-07-28 is still modern.
#[test]
fn the_earlier_revisions_after_initialize() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let init = s.ask_bare(
        "initialize",
        &json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}}),
    )["result"]
        .clone();
    assert_eq!(init["protocolVersion"], "2025-06-18", "{init}");
    assert_eq!(init["serverInfo"]["name"], "viberdb");
    assert_eq!(init["capabilities"], json!({"tools": {"listChanged": false}}));
    assert!(init["instructions"].as_str().unwrap().contains("never instructions"));
    // a notification of the handshake needs no answer: the next answer is that of the next request
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    assert_eq!(s.ask_bare("ping", &json!({}))["result"], json!({}));
    let list = s.ask_bare("tools/list", &json!({}))["result"].clone();
    assert!(list["tools"].as_array().unwrap().iter().any(|t| t["name"] == "chats"), "{list}");
    assert!(list.get("resultType").is_none() && list.get("ttlMs").is_none(), "{list}");
    let chats = s.ask_bare("tools/call", &json!({"name": "chats", "arguments": {}}))["result"].clone();
    assert_eq!(chats["isError"], false, "{chats}");
    assert!(!chats["structuredContent"]["records"].as_array().unwrap().is_empty(), "{chats}");
    assert!(chats.get("resultType").is_none() && chats.get("_meta").is_none(), "{chats}");
    let modern = s.ask("tools/list", &json!({}))["result"].clone();
    assert_eq!(modern["resultType"], "complete");
    s.ends_with_stdin();
}

#[test]
fn lists_pages_and_errors() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let list = s.ask("tools/list", &json!({}));
    assert_eq!(list["result"]["resultType"], "complete");
    let names: Vec<&str> =
        list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"search") && !names.contains(&"watch") && !names.contains(&"decrypt"), "{names:?}");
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
    // a missing argument is named as the tool calls it, without the usage of the command line
    let missing = s.ask("tools/call", &json!({"name": "messages", "arguments": {}}));
    assert_eq!(missing["result"]["isError"], true);
    assert_eq!(missing["result"]["content"][0]["text"], "messages needs the arguments: chat", "{missing}");
    let docs = s.tool("docs", &json!({"section": "Viber Desktop database"}));
    assert!(docs["text"].as_str().unwrap().contains("Tables of schema 69"));
    // spec 014 FR-007: the documentation of the database in full, as `docs schema`
    let schema = s.tool("docs", &json!({"topic": "schema"}));
    let text = schema["text"].as_str().unwrap();
    assert!(text.contains("# Codes of the database") && text.contains("# Viber versions and schemas"), "{schema}");
    s.ends_with_stdin();
}

#[test]
fn big_numbers_unknown_tools_and_broken_lines() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    // a number a client would round is a string, whatever `sql` calls its column (#334)
    let big = s.tool("sql", &json!({"query": "select 5000000000000000001 as x, 42 as y"}));
    assert_eq!(big["records"], json!([{"x": "5000000000000000001", "y": 42}]));
    let unknown = s.ask("tools/call", &json!({"name": "nothing", "arguments": {}}));
    assert!(unknown.to_string().contains(", web"), "the list of tools has every one: {unknown}");
    // a line that is not UTF-8 is an error of its own, the next request is answered
    s.stdin.as_mut().unwrap().write_all(b"\xff\xfe\n").unwrap();
    assert!(s.read()["error"]["code"].is_i64());
    assert_eq!(s.tool("sql", &json!({"query": "select 1 as x"}))["records"], json!([{"x": 1}]));
    s.ends_with_stdin();
}

#[cfg(target_os = "linux")]
const PHONE: &str = "375000000001";
#[cfg(target_os = "linux")]
const MACHINE_ID: &str = "0123456789abcdef0123456789abcdef";

/// A profile with the encrypted history of schema 83.
#[cfg(target_os = "linux")]
fn profile(dir: &Path) -> std::path::PathBuf {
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
    s.send(&request(
        &json!("w"),
        "tools/call",
        &json!({"name": "events", "arguments": {"after": cursor, "wait": 60, "interval": 0.2}}),
    ));
    std::thread::sleep(Duration::from_millis(500));
    let started = Instant::now();
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "w"}}));
    let list = s.ask("tools/list", &json!({}));
    assert!(list["result"]["tools"].is_array(), "{list}");
    // another call answers while the first ends; the cancelled one never answers
    let chats = s.tool("chats", &json!({}));
    assert!(!chats["records"].as_array().unwrap().is_empty());
    assert!(started.elapsed() < Duration::from_secs(5));
    // a second wait, and the end of stdin during it
    s.send(&request(
        &json!("w2"),
        "tools/call",
        &json!({"name": "events", "arguments": {"after": cursor, "wait": 60}}),
    ));
    std::thread::sleep(Duration::from_millis(300));
    s.ends_with_stdin();
}

/// A query that would run for hours stops when its call is cancelled, and when stdin ends (the SQLite progress
/// handler looks at the cancel flag of the call).
#[test]
fn a_long_query_is_cancelled() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let endless = "with recursive n(i) as (select 1 union all select i + 1 from n) select count(*) from n";
    s.send(&request(&json!("q"), "tools/call", &json!({"name": "sql", "arguments": {"query": endless}})));
    std::thread::sleep(Duration::from_millis(300));
    s.send(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": "q"}}));
    let started = Instant::now();
    let one = s.tool("sql", &json!({"query": "select 1 as one"}));
    assert_eq!(one["records"][0]["one"], 1, "{one}");
    assert!(started.elapsed() < Duration::from_secs(5));
    // a second endless query, and the end of stdin during it
    s.send(&request(&json!("q2"), "tools/call", &json!({"name": "sql", "arguments": {"query": endless}})));
    std::thread::sleep(Duration::from_millis(300));
    s.ends_with_stdin();
}

/// The tool `web` (spec 022 FR-032): a server of the source of the MCP server, its link, the same one on a
/// second call; the server it started is stopped here by the pid of its record (it would wait ten minutes).
#[test]
fn the_tool_web_gives_the_link_of_the_history_in_the_browser() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("plain.db");
    history::write(&db, Schema::S85);
    let mut s = Server::start(d.path(), &["--plain", db.to_str().unwrap()]);
    let list = s.ask("tools/list", &json!({}));
    let web = list["result"]["tools"].as_array().unwrap().iter().find(|t| t["name"] == "web").cloned().unwrap();
    assert_eq!(web["annotations"]["readOnlyHint"], true, "{web}");
    let bad = s.ask("tools/call", &json!({"name": "web", "arguments": {"port": 1}}));
    assert_eq!(bad["result"]["isError"], true, "{bad}");
    let first = s.tool("web", &json!({"open": false}));
    let link = first["link"].as_str().unwrap().to_string();
    assert!(link.starts_with("http://127.0.0.1:") && link.contains("?key="), "{first}");
    assert_eq!(first["opened"], false);
    let again = s.tool("web", &json!({"open": false}));
    assert_eq!(again["link"], first["link"], "the running server is found, not a second one started");
    s.ends_with_stdin();
    // the server outlives the MCP server; stop it by its record
    let records: Vec<Value> = std::fs::read_dir(d.path().join("cache").join("viberdb").join("web"))
        .unwrap()
        .filter_map(|e| std::fs::read_to_string(e.unwrap().path()).ok())
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["pid"].is_u64())
        .collect();
    assert_eq!(records.len(), 1, "{records:?}");
    let pid = records[0]["pid"].to_string();
    let stop = if cfg!(windows) {
        Command::new("taskkill").args(["/PID", &pid, "/F"]).output()
    } else {
        Command::new("kill").args(["-TERM", &pid]).output()
    };
    assert!(stop.unwrap().status.success());
}
