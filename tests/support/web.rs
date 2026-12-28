//! A running `viberdb web` for the tests, spoken to over raw TCP.
#![allow(dead_code, reason = "each test crate uses a part")]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

use crate::history;

pub const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// A running server and what it printed.
pub struct Web {
    pub child: Child,
    pub host: String,
    pub key: String,
    pub dir: tempfile::TempDir,
    pub db: std::path::PathBuf,
}

impl Web {
    pub fn start() -> Web {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("plain.db");
        history::write(&db, history::Schema::S83);
        let source = ["--plain".to_string(), db.to_string_lossy().into_owned()];
        Web::of(dir, db, &source)
    }

    /// The server of the source the options `source` give, with its home in `dir`.
    pub fn of(dir: tempfile::TempDir, db: std::path::PathBuf, source: &[String]) -> Web {
        let mut child = home(Command::new(BIN), dir.path())
            .args(source)
            .args(["web", "--no-open"])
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
        Web { child, host: host.to_string(), key: key.to_string(), dir, db }
    }

    /// A request as raw text; the answer as (status, head, body).
    pub fn raw(&self, request: &str) -> (u16, String, String) {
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
    pub fn ask(&self, method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> (u16, String, String) {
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
    pub fn cookie(&self) -> String {
        let (status, head, _) = self.ask("GET", &format!("/?key={}", self.key), &[], "");
        assert_eq!(status, 303, "{head}");
        let set = head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap();
        set.split(';').next().unwrap().to_string()
    }
}

/// The command with its home (and so its cache) in `dir`: the record of a running server stays out of the
/// cache of the user running the tests.
pub fn home(mut c: Command, dir: &std::path::Path) -> Command {
    c.env("HOME", dir).env("LOCALAPPDATA", dir).env("VIBERDB_NO_UPDATE_CHECK", "1");
    c.env_remove("XDG_CACHE_HOME").env_remove("VIBERDB_CONFIG");
    c
}

impl Drop for Web {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
