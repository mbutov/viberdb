//! `viberdb web` (spec 022): the binary on the synthetic history, spoken to over raw TCP - the safety rules
//! of contracts/http.md for every route, and the API equal to the commands.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

#[path = "support/history.rs"]
mod history;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// A running server and what it printed.
struct Web {
    child: Child,
    host: String,
    key: String,
    _dir: tempfile::TempDir,
    db: std::path::PathBuf,
}

impl Web {
    fn start() -> Web {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("plain.db");
        history::write(&db, history::Schema::S83);
        let mut child = Command::new(BIN)
            .args(["--plain", db.to_str().unwrap(), "web", "--no-open"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        BufReader::new(child.stderr.take().unwrap()).read_line(&mut line).unwrap();
        let link = line.split_whitespace().find(|w| w.starts_with("http://")).unwrap_or_else(|| panic!("{line}"));
        let rest = link.trim_start_matches("http://");
        let (host, key) = rest.split_once("/?key=").unwrap();
        Web { child, host: host.to_string(), key: key.to_string(), _dir: dir, db }
    }

    /// A request as raw text; the answer as (status, head, body).
    fn raw(&self, request: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(&self.host).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        let text = String::from_utf8_lossy(&out).to_string();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head.split(' ').nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, head.to_string(), body.to_string())
    }

    /// A request with the given headers (Host is added unless given).
    fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
        let mut r = format!("{method} {path} HTTP/1.1\r\n");
        if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("host")) {
            r.push_str(&format!("Host: {}\r\n", self.host));
        }
        for (k, v) in headers {
            r.push_str(&format!("{k}: {v}\r\n"));
        }
        r.push_str(&format!("Content-Length: {}\r\n\r\n{body}", body.len()));
        self.raw(&r)
    }

    /// The session cookie the key gives.
    fn cookie(&self) -> String {
        let (status, head, _) = self.ask("GET", &format!("/?key={}", self.key), &[], "");
        assert_eq!(status, 303, "{head}");
        let set = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap();
        set.split(';').next().unwrap().to_string()
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn json(body: &str) -> serde_json::Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

#[test]
fn nothing_without_the_session_or_from_elsewhere() {
    let w = Web::start();
    let cookie = w.cookie();
    let origin = format!("http://{}", w.host);
    let bad_host = format!("evil.example:{}", w.host.rsplit(':').next().unwrap());
    type Case<'a> = (&'a str, &'a str, Vec<(&'a str, &'a str)>);
    let refused: Vec<Case<'_>> = vec![
        ("GET", "/", vec![]),
        ("GET", "/api/tools", vec![]),
        ("GET", "/assets/app.js", vec![]),
        ("POST", "/api/call/chats", vec![]),
        ("GET", "/?key=00", vec![]),
        ("GET", "/api/tools", vec![("Cookie", "vdb=00")]),
        ("GET", "/api/tools", vec![("Host", &bad_host), ("Cookie", &cookie)]),
        ("POST", "/api/call/chats", vec![("Cookie", &cookie), ("Origin", "http://evil.example")]),
        ("POST", "/api/call/chats", vec![("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")]),
    ];
    for (method, path, headers) in &refused {
        let (status, _, body) = w.ask(method, path, headers, "{}");
        assert_eq!(status, 403, "{method} {path} {headers:?}");
        assert!(!body.contains("Alice") && !body.contains("records"), "{body}");
    }
    let (status, _, _) = w.ask("GET", "/api/tools", &[("Cookie", &cookie), ("Origin", &origin)], "");
    assert_eq!(status, 200);
}

#[test]
fn every_answer_carries_the_safety_headers() {
    let w = Web::start();
    let cookie = w.cookie();
    for (method, path) in [("GET", "/"), ("GET", "/assets/app.css"), ("GET", "/api/tools"), ("GET", "/nope")] {
        let (_, head, _) = w.ask(method, path, &[("Cookie", &cookie)], "");
        for h in [
            "Content-Security-Policy: default-src 'self'",
            "X-Content-Type-Options: nosniff",
            "Cache-Control: no-store",
        ] {
            assert!(head.contains(h), "{path}: {h}\n{head}");
        }
        assert!(!head.contains("Access-Control"), "{path}");
    }
    let (_, head, _) = w.ask("GET", "/api/tools", &[], "");
    assert!(head.contains("Content-Security-Policy"), "a refusal too");
    assert_eq!(w.raw("BROKEN\r\n\r\n").0, 400);
    assert_eq!(w.ask("PUT", "/", &[("Cookie", &cookie)], "").0, 405);
}

#[test]
fn the_api_gives_the_records_of_the_commands() {
    let w = Web::start();
    let cookie = w.cookie();
    let (status, _, body) = w.ask("POST", "/api/call/chats", &[("Cookie", &cookie)], "{}");
    assert_eq!(status, 200, "{body}");
    let got = json(&body)["records"].clone();
    let out =
        Command::new(BIN).args(["--plain", w.db.to_str().unwrap(), "--format", "json", "chats"]).output().unwrap();
    let want: Vec<serde_json::Value> =
        String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(got, serde_json::Value::Array(want));
    let (status, _, body) = w.ask("POST", "/api/call/messages", &[("Cookie", &cookie)], r#"{"chat": "10", "page": 2}"#);
    assert_eq!((status, json(&body)["records"].as_array().map(Vec::len)), (200, Some(2)), "{body}");
    assert!(json(&body)["next"]["offset"].is_number(), "{body}");
    // a writing option is not a parameter of a tool; a writing command is not a tool
    let (status, _, body) = w.ask("POST", "/api/call/attachments", &[("Cookie", &cookie)], r#"{"copy_to": "/tmp/x"}"#);
    assert_eq!(status, 400, "{body}");
    let (status, _, body) = w.ask("POST", "/api/call/backup", &[("Cookie", &cookie)], "{}");
    assert_eq!(status, 400, "{body}");
    let (status, _, _) = w.ask("POST", "/api/call/chats", &[("Cookie", &cookie)], "[1]");
    assert_eq!(status, 400);
    let (status, _, body) = w.ask("GET", "/api/tools", &[("Cookie", &cookie)], "");
    assert!(status == 200 && json(&body)["tools"].as_array().is_some_and(|t| t.len() > 5), "{body}");
}

#[cfg(unix)]
#[test]
fn an_interruption_stops_it_with_success() {
    let mut w = Web::start();
    let pid = w.child.id().to_string();
    assert!(Command::new("kill").args(["-INT", &pid]).status().unwrap().success());
    let status = w.child.wait().unwrap();
    assert_eq!(status.code(), Some(0));
    assert!(TcpStream::connect(&w.host).is_err(), "the port is free");
}

#[test]
fn a_source_that_cannot_be_read_stops_it_before_it_listens() {
    let out = Command::new(BIN).args(["--plain", "/nonexistent/viber.db", "web", "--no-open"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("viberdb web: "), "{out:?}");
}
