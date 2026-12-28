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
        let mut child = home(Command::new(BIN), dir.path())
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

/// The command with its home (and so its cache) in `dir`: the record of a running server stays out of the
/// cache of the user running the tests.
fn home(mut c: Command, dir: &std::path::Path) -> Command {
    c.env("HOME", dir).env("LOCALAPPDATA", dir).env("VIBERDB_NO_UPDATE_CHECK", "1");
    c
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
    // the pages show every phone, as the command with --phones
    let out = Command::new(BIN)
        .args(["--plain", w.db.to_str().unwrap(), "--phones", "--format", "json", "chats"])
        .output()
        .unwrap();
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

#[test]
fn the_pages_icons_and_what_the_page_says_about_viberdb() {
    let w = Web::start();
    let cookie = w.cookie();
    for (path, kind) in [
        ("/", "text/html"),
        ("/assets/app.js", "text/javascript"),
        ("/assets/i18n.js", "text/javascript"),
        ("/assets/chats.js", "text/javascript"),
        ("/assets/messages.js", "text/javascript"),
        ("/assets/search.js", "text/javascript"),
        ("/assets/app.css", "text/css"),
        ("/assets/favicon.svg", "image/svg+xml"),
        ("/assets/logo.svg", "image/svg+xml"),
    ] {
        let (status, head, _) = w.ask("GET", path, &[("Cookie", &cookie)], "");
        assert!(status == 200 && head.contains(&format!("Content-Type: {kind}")), "{path}\n{head}");
    }
    assert_eq!(w.ask("GET", "/assets/../Cargo.toml", &[("Cookie", &cookie)], "").0, 404);
    let (status, _, body) = w.ask("GET", "/api/about", &[("Cookie", &cookie)], "");
    let about = json(&body);
    assert_eq!((status, about["version"].as_str()), (200, Some(env!("CARGO_PKG_VERSION"))), "{body}");
    assert_eq!(about["site"], "https://mbutov.github.io/viberdb/");
}

#[test]
fn the_carried_pages_run_nothing_from_the_history_or_the_internet() {
    for (name, text) in [
        ("index.html", include_str!("../src/web/assets/index.html")),
        ("app.js", include_str!("../src/web/assets/app.js")),
        ("chats.js", include_str!("../src/web/assets/chats.js")),
        ("messages.js", include_str!("../src/web/assets/messages.js")),
        ("search.js", include_str!("../src/web/assets/search.js")),
        ("people.js", include_str!("../src/web/assets/people.js")),
        ("dates.js", include_str!("../src/web/assets/dates.js")),
        ("live.js", include_str!("../src/web/assets/live.js")),
        ("state.js", include_str!("../src/web/assets/state.js")),
        ("i18n.js", include_str!("../src/web/assets/i18n.js")),
        ("login.html", include_str!("../src/web/assets/login.html")),
        ("app.css", include_str!("../src/web/assets/app.css")),
    ] {
        for bad in ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "eval(", "new Function", "style="]
        {
            assert!(!text.contains(bad), "{name} has {bad}");
        }
        let foreign: Vec<&str> = text
            .split(['"', '\'', ' ', '(', ')'])
            .filter(|w| w.starts_with("http://") || w.starts_with("https://"))
            .filter(|w| !w.starts_with("https://mbutov.github.io/viberdb/"))
            .collect();
        assert!(foreign.is_empty(), "{name} loads {foreign:?}");
    }
}

#[test]
fn files_and_avatars_only_of_the_history() {
    let w = Web::start();
    let cookie = w.cookie();
    // a plain copy has no files and no avatars; a path in the address is never read
    for path in [
        "/file?chat=10&ts=1765000300000&token=1005",
        "/file?chat=10&ts=1765000300000&token=1005&thumb=1",
        "/avatar/chat/10",
        "/avatar/contact/2",
        "/avatar/chat/../../etc/passwd",
        "/avatar/other/1",
    ] {
        assert_eq!(w.ask("GET", path, &[("Cookie", &cookie)], "").0, 404, "{path}");
    }
    assert_eq!(w.ask("GET", "/file?path=/etc/passwd", &[("Cookie", &cookie)], "").0, 400);
}

#[test]
fn a_search_gives_what_the_command_gives() {
    let w = Web::start();
    let cookie = w.cookie();
    for args in [r#"{"text": "hello"}"#, r#"{"text": "o", "kind": "group"}"#, r#"{"type": ["photo", "file"]}"#] {
        let (status, _, body) = w.ask("POST", "/api/call/search", &[("Cookie", &cookie)], args);
        assert_eq!(status, 200, "{body}");
        let tokens = |records: &[serde_json::Value]| -> Vec<String> {
            records.iter().map(|r| r["token"].to_string().trim_matches('"').to_string()).collect()
        };
        let got = tokens(json(&body)["records"].as_array().unwrap());
        let a: serde_json::Value = serde_json::from_str(args).unwrap();
        let mut cli = vec![
            "--plain".to_string(),
            w.db.to_str().unwrap().to_string(),
            "--format".into(),
            "json".into(),
            "search".into(),
        ];
        if let Some(k) = a["kind"].as_str() {
            cli.extend(["--kind".into(), k.into()]);
        }
        for t in a["type"].as_array().into_iter().flatten() {
            cli.extend(["--type".into(), t.as_str().unwrap().into()]);
        }
        if let Some(t) = a["text"].as_str() {
            cli.push(t.into());
        }
        let out = Command::new(BIN).args(&cli).output().unwrap();
        let want: Vec<serde_json::Value> =
            String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        assert!(!want.is_empty(), "{args}: the case finds something");
        assert_eq!(got, tokens(&want), "{args}");
    }
}

#[test]
fn the_same_source_again_opens_the_running_server() {
    let w = Web::start();
    let out = home(Command::new(BIN), w._dir.path())
        .args(["--plain", w.db.to_str().unwrap(), "web", "--no-open"])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert!(err.contains("already open at") && err.contains(&format!("http://{}/?key={}", w.host, w.key)), "{err}");
    // another source is not the running one
    let out = home(Command::new(BIN), w._dir.path())
        .args(["--plain", "/nonexistent.db", "web", "--no-open"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn two_servers_at_once_do_not_end_each_others_sessions() {
    let (a, b) = (Web::start(), Web::start());
    assert_ne!(a.host, b.host, "each gets its own port");
    let (ca, cb) = (a.cookie(), b.cookie());
    assert_ne!(ca.split('=').next(), cb.split('=').next(), "a cookie name per port");
    // the browser sends the cookies of 127.0.0.1 to every port
    let both = format!("{ca}; {cb}");
    for w in [&a, &b] {
        assert_eq!(w.ask("GET", "/api/tools", &[("Cookie", &both)], "").0, 200, "{}", w.host);
    }
    assert_eq!(a.ask("GET", "/api/tools", &[("Cookie", &cb)], "").0, 403, "one server's session is not the other's");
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

/// The bytes of a chunked body.
fn unchunk(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut at = 0;
    loop {
        let end = at + raw[at..].windows(2).position(|w| w == b"\r\n").unwrap();
        let n = usize::from_str_radix(std::str::from_utf8(&raw[at..end]).unwrap(), 16).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&raw[end + 2..end + 2 + n]);
        at = end + 2 + n + 2;
    }
}

/// The head of the answer to a form `body` posted to `/api/export`, and the entries of its archive.
fn export_of(w: &Web, cookie: &str, body: &str) -> (String, Vec<String>) {
    let req = format!(
        "POST /api/export HTTP/1.1\r\nHost: {}\r\nCookie: {cookie}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
        w.host,
        body.len()
    );
    let mut s = TcpStream::connect(&w.host).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|x| x == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let zip = unchunk(&raw[split + 4..]);
    // the entries in the central directory
    let names = zip
        .windows(4)
        .enumerate()
        .filter(|(_, x)| *x == [0x50, 0x4b, 0x01, 0x02])
        .map(|(i, _)| {
            let n = usize::from(u16::from_le_bytes([zip[i + 28], zip[i + 29]]));
            String::from_utf8_lossy(&zip[i + 46..i + 46 + n]).to_string()
        })
        .collect();
    (head, names)
}

/// The files `viberdb export` writes with `args`, sorted.
fn export_files(w: &Web, args: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("x");
    let status = Command::new(BIN)
        .args(["--plain", w.db.to_str().unwrap(), "export", "-o", out.to_str().unwrap()])
        .args(args)
        .output()
        .unwrap()
        .status;
    assert!(status.success());
    let mut want: Vec<String> =
        walk(&out).into_iter().map(|p| p.strip_prefix(&out).unwrap().to_string_lossy().replace('\\', "/")).collect();
    want.sort();
    want
}

/// Spec 022 User Story 6: the archive of a chat has what `export` writes, and nothing stays behind.
#[test]
fn an_export_is_a_zip_of_what_export_writes() {
    let w = Web::start();
    let cookie = w.cookie();
    let (head, names) = export_of(&w, &cookie, "chat=10&since=2025-12-01");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Type: application/zip"), "{head}");
    assert!(head.contains("filename=\"Alice-2025-12-01.zip\""), "{head}");
    assert_eq!(names, export_files(&w, &["--since", "2025-12-01", "--", "10"]));
    assert!(
        !walk(w._dir.path()).iter().any(|p| p.to_string_lossy().contains("web-export-")),
        "the temporary export is gone"
    );
    let (status, _, _) = w.ask("POST", "/api/export", &[("Cookie", &cookie)], "since=2025");
    assert_eq!(status, 400, "no chat");
}

/// Several chats in one archive, as the choice in the list of chats sends them (empty dates included).
#[test]
fn an_export_of_several_chats() {
    let w = Web::start();
    let cookie = w.cookie();
    let (head, names) = export_of(&w, &cookie, "chat=10&chat=20&since=&until=");
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("filename=\"chats.zip\""), "{head}");
    let want = export_files(&w, &["--", "10", "20"]);
    assert!(want.iter().any(|n| n.starts_with("10/")) && want.iter().any(|n| n.starts_with("20/")), "{want:?}");
    assert_eq!(names, want);
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

/// Spec 022 User Story 7: the network mode refuses to start without a password; with one, a request without the
/// session gets the login page and nothing else, a wrong password stops the checks for a while, the right one gives the session.
#[test]
fn the_network_mode_needs_a_password() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("plain.db");
    history::write(&db, history::Schema::S83);
    let plain = db.to_str().unwrap();
    let out = home(Command::new(BIN), dir.path())
        .args(["--plain", plain, "web", "--no-open", "--listen", "0.0.0.0:0"])
        .env_remove("VIBERDB_WEB_PASSWORD")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("a password is needed"), "{out:?}");
    let pw = dir.path().join("pw");
    std::fs::write(&pw, "s3cret\nignored\n").unwrap();
    let mut child = home(Command::new(BIN), dir.path())
        .args(["--plain", plain, "web", "--no-open", "--listen", "0.0.0.0:0", "--password-file", pw.to_str().unwrap()])
        .env_remove("VIBERDB_WEB_PASSWORD")
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut err = BufReader::new(child.stderr.take().unwrap());
    let (mut warning, mut line) = (String::new(), String::new());
    err.read_line(&mut warning).unwrap();
    err.read_line(&mut line).unwrap();
    assert!(warning.contains("WARNING") && warning.contains("not encrypted"), "{warning}");
    let host = line.split("http://").nth(1).unwrap().split('/').next().unwrap().to_string();
    let w = Web { child, host: host.clone(), key: String::new(), _dir: dir, db };
    let (status, _, body) = w.ask("GET", "/", &[], "");
    assert!(status == 200 && body.contains("name=\"password\""), "the login page: {body}");
    assert_eq!(w.ask("GET", "/api/tools", &[], "").0, 403);
    assert_eq!(w.ask("GET", "/assets/app.css", &[], "").0, 200, "its styles");
    assert_eq!(w.ask("GET", "/assets/app.js", &[], "").0, 403, "nothing more");
    let (status, _, body) = w.ask("POST", "/login", &[], "password=wrong");
    assert!(status == 403 && body.contains("Wrong password, the next try in 1 s"), "{body}");
    // during the wait no password is checked, the right one neither
    let (status, head, _) = w.ask("POST", "/login", &[], "password=s3cret");
    assert!(status == 403 && !head.contains("Set-Cookie"), "{head}");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (status, head, body) = w.ask("POST", "/login", &[("Origin", "http://evil.example")], "password=s3cret");
    assert!(status == 403 && !head.contains("Set-Cookie") && !body.contains("password"), "another site: {head}");
    let (status, head, _) = w.ask("POST", "/login", &[], "password=s3cret");
    assert_eq!(status, 303, "{head}");
    let cookie =
        head.lines().find_map(|l| l.strip_prefix("Set-Cookie: ")).unwrap().split(';').next().unwrap().to_string();
    assert_eq!(w.ask("GET", "/api/tools", &[("Cookie", &cookie)], "").0, 200);
    other_devices_get_in(&w, &cookie);
}

/// With the session of the network mode: what a device keeps, and the names it may ask by.
fn other_devices_get_in(w: &Web, cookie: &str) {
    let (_, head, _) = w.ask("GET", "/avatar/contact/2", &[("Cookie", cookie)], "");
    assert!(head.contains("Cache-Control: no-store"), "another device keeps no avatars: {head}");
    // another address or a name of this computer on the port (a phone of the network), not a name of another
    // site (DNS rebinding)
    let port = w.host.rsplit(':').next().unwrap();
    for (name, want) in [("192.168.1.5", 200), ("[fe80::1]", 200), ("localhost", 200), ("rebind.example", 403)] {
        let other = format!("{name}:{port}");
        assert_eq!(w.ask("GET", "/api/tools", &[("Host", &other), ("Cookie", cookie)], "").0, want, "{name}");
    }
}

#[test]
fn idle_ends_a_server_nobody_asks() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("plain.db");
    history::write(&db, history::Schema::S83);
    let start = std::time::Instant::now();
    let out = home(Command::new(BIN), dir.path())
        .args(["--plain", db.to_str().unwrap(), "web", "--no-open", "--idle", "0"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(start.elapsed().as_secs() < 10, "it ended by itself");
}

#[test]
fn a_source_that_cannot_be_read_stops_it_before_it_listens() {
    let out = Command::new(BIN).args(["--plain", "/nonexistent/viber.db", "web", "--no-open"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("viberdb web: "), "{out:?}");
}

/// The keys of each language of `i18n.js` (`TEXTS = { en: { key: "text", ... }, ru: { ... } }`), in order, a
/// key as often as it is written; the texts are skipped, so a colon in one is no key.
fn i18n_keys(src: &str) -> Vec<(String, Vec<String>)> {
    let body = &src[src.find("const TEXTS = {").expect("TEXTS") + "const TEXTS = {".len()..];
    let mut langs: Vec<(String, Vec<String>)> = Vec::new();
    let (mut depth, mut word, mut chars) = (0, String::new(), body.chars().peekable());
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                while let Some(s) = chars.next() {
                    match s {
                        '\\' => {
                            chars.next();
                        }
                        '"' => break,
                        _ => {}
                    }
                }
                word.clear();
            }
            '/' if chars.peek() == Some(&'/') => {
                for s in chars.by_ref() {
                    if s == '\n' {
                        break;
                    }
                }
                word.clear();
            }
            '{' => {
                depth += 1;
                word.clear();
            }
            '}' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                word.clear();
            }
            ':' => {
                let key = std::mem::take(&mut word);
                match depth {
                    0 => langs.push((key, Vec::new())),
                    _ => langs.last_mut().expect("a language").1.push(key),
                }
            }
            c if c.is_ascii_alphanumeric() || c == '_' => word.push(c),
            _ => word.clear(),
        }
    }
    langs
}

#[test]
fn every_text_of_the_pages_is_there_once_in_both_languages() {
    let langs = i18n_keys(include_str!("../src/web/assets/i18n.js"));
    assert_eq!(langs.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["en", "ru"]);
    for (lang, keys) in &langs {
        let mut seen = std::collections::BTreeSet::new();
        let twice: Vec<&String> = keys.iter().filter(|k| !seen.insert(*k)).collect();
        assert!(twice.is_empty(), "{lang}: written twice (the later one wins): {twice:?}");
    }
    let set = |i: usize| langs[i].1.iter().cloned().collect::<std::collections::BTreeSet<String>>();
    let (en, ru) = (set(0), set(1));
    assert_eq!(en.difference(&ru).collect::<Vec<_>>(), Vec::<&String>::new(), "only in en");
    assert_eq!(ru.difference(&en).collect::<Vec<_>>(), Vec::<&String>::new(), "only in ru");
    // every literal t("key") of the scripts has its text (keys made of parts, as "role_" + r, are not literal)
    for (name, text) in [
        ("app.js", include_str!("../src/web/assets/app.js")),
        ("chats.js", include_str!("../src/web/assets/chats.js")),
        ("dates.js", include_str!("../src/web/assets/dates.js")),
        ("live.js", include_str!("../src/web/assets/live.js")),
        ("messages.js", include_str!("../src/web/assets/messages.js")),
        ("people.js", include_str!("../src/web/assets/people.js")),
        ("search.js", include_str!("../src/web/assets/search.js")),
        ("state.js", include_str!("../src/web/assets/state.js")),
    ] {
        for (at, _) in text.match_indices("t(\"") {
            // t itself, not the end of a longer name (new Event("change"))
            if text[..at].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let part = &text[at + 3..];
            let key = &part[..part.find('"').expect("a closing quote")];
            let literal = part[key.len() + 1..].starts_with([')', ',']);
            assert!(!literal || en.contains(key), "{name}: t(\"{key}\") has no text");
        }
    }
}

/// Over the limit of connections a request gets 503 busy, not a reset (#283); the slots come back when the
/// connections end.
#[test]
fn a_request_over_the_limit_of_connections_gets_busy() {
    let w = Web::start();
    let idle: Vec<TcpStream> = (0..32).map(|_| TcpStream::connect(&w.host).unwrap()).collect();
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (status, _, body) = w.ask("GET", "/api/tools", &[], "");
    assert_eq!((status, body.as_str()), (503, "busy: too many connections"));
    drop(idle);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(w.ask("GET", "/api/tools", &[], "").0, 403, "a slot again (no session here)");
}
