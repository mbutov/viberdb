//! The export of `viberdb web` (spec 022 User Story 6): the archive equal to what `export` writes, how far it is
//! by the id of the page, nothing left behind.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

#[path = "support/history.rs"]
mod history;
#[path = "support/web.rs"]
mod web;

use web::{BIN, Web, home};

/// The files of an export: name and content.
type Files = BTreeMap<String, Vec<u8>>;

/// The id a page sends.
const ID: &str = "0123456789abcdef0123456789abcdef";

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

/// Posts a form to `/api/export`; the connection, before anything of the answer is read.
fn post(w: &Web, cookie: &str, body: &str) -> TcpStream {
    let req = format!(
        "POST /api/export HTTP/1.1\r\nHost: {}\r\nCookie: {cookie}\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
        w.host,
        body.len()
    );
    let mut s = TcpStream::connect(&w.host).unwrap();
    s.write_all(req.as_bytes()).unwrap();
    s
}

/// The head of the answer to a form `body` posted to `/api/export`, and the entries of its archive.
fn export_of(w: &Web, cookie: &str, body: &str) -> (String, Files) {
    let mut raw = Vec::new();
    post(w, cookie, body).read_to_end(&mut raw).unwrap();
    let split = raw.windows(4).position(|x| x == b"\r\n\r\n").unwrap();
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    (head, unzip(&unchunk(&raw[split + 4..])))
}

/// The entries of a stored archive, by its central directory.
fn unzip(zip: &[u8]) -> Files {
    let u16_at = |at: usize| usize::from(u16::from_le_bytes([zip[at], zip[at + 1]]));
    let u32_at = |at: usize| u32::from_le_bytes([zip[at], zip[at + 1], zip[at + 2], zip[at + 3]]) as usize;
    let end = zip.len() - 22;
    let mut at = u32_at(end + 16);
    let mut out = Files::new();
    for _ in 0..u16_at(end + 10) {
        let (size, n, local) = (u32_at(at + 20), u16_at(at + 28), u32_at(at + 42));
        let name = String::from_utf8(zip[at + 46..at + 46 + n].to_vec()).unwrap();
        let data = local + 30 + u16_at(local + 26) + u16_at(local + 28);
        assert!(out.insert(name.clone(), zip[data..data + size].to_vec()).is_none(), "{name} twice");
        at += 46 + n + u16_at(at + 30);
    }
    out
}

fn names_of(files: &Files) -> Vec<String> {
    files.keys().cloned().collect()
}

/// The files `viberdb export` writes with `args` from the source of the server.
fn export_files(w: &Web, args: &[&str]) -> Files {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("x");
    let source = if w.db.is_dir() { "--backup" } else { "--plain" };
    let r = home(Command::new(BIN), w.dir.path())
        .args([source, w.db.to_str().unwrap(), "--phones", "export", "-o", out.to_str().unwrap()])
        .args(args)
        .output()
        .unwrap();
    assert!(r.status.success(), "{r:?}");
    let name = |p: &Path| p.strip_prefix(&out).unwrap().to_string_lossy().replace('\\', "/");
    walk(&out).iter().map(|p| (name(p), std::fs::read(p).unwrap())).collect()
}

/// The export with the time it was made taken out of its texts.
fn without_time(files: Files) -> Files {
    let marker: Value = serde_json::from_slice(&files["viberdb-export.json"]).unwrap();
    let now = marker["updated"].as_str().unwrap().to_string();
    let text = |b: Vec<u8>| match String::from_utf8(b) {
        Ok(s) => s.replace(&now, "NOW").into_bytes(),
        Err(e) => e.into_bytes(),
    };
    files.into_iter().map(|(n, b)| (n, text(b))).collect()
}

/// The temporary directory of a running export.
fn temporary(w: &Web) -> Option<PathBuf> {
    let mut dirs = vec![w.dir.path().to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("web-export-") {
                return Some(e.path());
            }
            if e.path().is_dir() {
                dirs.push(e.path());
            }
        }
    }
    None
}

/// What the page is told about the export `ID`.
fn progress(w: &Web, cookie: &str) -> Value {
    let (status, _, body) = w.ask("GET", &format!("/api/export/{ID}"), &[("Cookie", cookie)], "");
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).unwrap()
}

/// Waits until the export `ID` is in `phase`.
fn wait_for(w: &Web, cookie: &str, phase: &str) -> Value {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let p = progress(w, cookie);
        if p["phase"] == phase {
            return p;
        }
        assert!(Instant::now() < end, "{phase}: {p}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A server of a backup copy whose messages of the chat 10 have files, each with a made-up content (the first one
/// of `first` bytes), and an avatar; the paths of the files, oldest first.
fn with_files(first: usize) -> (Web, Vec<PathBuf>) {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy");
    std::fs::create_dir_all(copy.join("files")).unwrap();
    let db = copy.join("history-1.db");
    history::write(&db, history::Schema::S83);
    let out = home(Command::new(BIN), dir.path())
        .args(["--plain", db.to_str().unwrap(), "--format", "json", "messages", "10"])
        .output()
        .unwrap();
    let (mut entries, mut paths) = (Vec::new(), Vec::new());
    for line in String::from_utf8(out.stdout).unwrap().lines() {
        let m: Value = serde_json::from_str(line).unwrap();
        if !m["file_name"].as_str().is_some_and(|n| !n.is_empty()) {
            continue;
        }
        let key = m["token"].to_string();
        let path = copy.join("files").join(&key);
        let content = if paths.is_empty() { vec![7; first] } else { format!("content of {key}").into_bytes() };
        std::fs::write(&path, content).unwrap();
        entries.push(json!({"path": format!("files/{key}"), "kind": "file", "key": key}));
        paths.push(path);
    }
    assert!(paths.len() > 1, "the chat has files");
    std::fs::write(copy.join("face"), "a face").unwrap();
    entries.push(json!({"path": "face", "kind": "avatar", "key": "contact-2"}));
    let account = json!({"id": history::OWNER, "default": true, "history": "history-1.db", "files": entries});
    let manifest = json!({"format": 1, "accounts": [account]});
    std::fs::write(copy.join("viberdb-backup.json"), manifest.to_string()).unwrap();
    let source = ["--backup".to_string(), copy.to_string_lossy().into_owned()];
    (Web::of(dir, copy, &source), paths)
}

/// Spec 022 User Story 6: the archive of a chat has what `export` writes, and nothing stays behind.
#[test]
fn an_export_is_a_zip_of_what_export_writes() {
    let w = Web::start();
    let cookie = w.cookie();
    let (head, files) = export_of(&w, &cookie, "chat=10&since=2025-12-01");
    let names = names_of(&files);
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("Content-Type: application/zip"), "{head}");
    assert!(head.contains("filename=\"Alice-2025-12-01.zip\""), "{head}");
    assert_eq!(names, names_of(&export_files(&w, &["--since", "2025-12-01", "--", "10"])));
    assert_eq!(temporary(&w), None, "the temporary export is gone");
    let (status, _, _) = w.ask("POST", "/api/export", &[("Cookie", &cookie)], "since=2025");
    assert_eq!(status, 400, "no chat");
}

/// Several chats in one archive, as the choice in the list of chats sends them (empty dates included).
#[test]
fn an_export_of_several_chats() {
    let w = Web::start();
    let cookie = w.cookie();
    let (head, files) = export_of(&w, &cookie, "chat=10&chat=20&since=&until=");
    let names = names_of(&files);
    assert!(head.starts_with("HTTP/1.1 200") && head.contains("filename=\"chats.zip\""), "{head}");
    let want = names_of(&export_files(&w, &["--", "10", "20"]));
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

/// With files and an avatar the archive has the content `export` writes, and the page hears of its end.
#[test]
fn the_files_of_the_messages_are_in_the_archive_as_export_copies_them() {
    let (w, paths) = with_files(100_000);
    let cookie = w.cookie();
    let (head, files) = export_of(&w, &cookie, &format!("chat=10&id={ID}"));
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert_eq!(files.keys().filter(|n| n.starts_with("10/files/")).count(), paths.len(), "{:?}", files.keys());
    assert!(files.keys().any(|n| n.starts_with("10/avatars/contact-2")), "{:?}", files.keys());
    assert!(without_time(files) == without_time(export_files(&w, &["--", "10"])), "the same content");
    assert_eq!(wait_for(&w, &cookie, "done"), json!({"phase": "done"}));
    assert_eq!(temporary(&w), None);
}

/// Larger than what the sockets of both sides hold: the server waits in the middle of it.
const BIG: usize = 64 * 1024 * 1024;

/// While the archive is on its way no copy of a message file is on the disk; a client that goes away takes the
/// temporary directory with it.
#[test]
fn a_dropped_download_leaves_nothing_and_files_are_never_copied() {
    let (w, _) = with_files(BIG);
    let cookie = w.cookie();
    let mut s = post(&w, &cookie, &format!("chat=10&id={ID}"));
    s.read_exact(&mut [0; 1024]).unwrap();
    let p = wait_for(&w, &cookie, "download");
    assert!(p["of"].as_u64() > p["done"].as_u64(), "{p}");
    let tmp = temporary(&w).expect("the temporary export");
    let made = walk(&tmp);
    assert!(made.iter().any(|f| f.ends_with("messages.jsonl")), "{made:?}");
    assert!(!made.iter().any(|f| f.components().any(|c| c.as_os_str() == "files" || c.as_os_str() == "avatars")));
    assert!(made.iter().map(|f| f.metadata().unwrap().len()).sum::<u64>() < 1024 * 1024, "{made:?}");
    drop(s);
    wait_for(&w, &cookie, "stopped");
    assert_eq!(temporary(&w), None);
}

/// "Cancel" of the page: the archive ends in the middle of a file, nothing stays; an ended export stays as it was.
#[test]
fn an_export_is_cancelled_by_its_id() {
    let (w, _) = with_files(BIG);
    let cookie = w.cookie();
    let stop = |method: &str, id: &str, cookie: &str| {
        w.ask(method, &format!("/api/export/{id}/stop"), &[("Cookie", cookie)], "").0
    };
    assert_eq!(stop("POST", ID, &cookie), 404, "nobody posted it");
    let mut s = post(&w, &cookie, &format!("chat=10&id={ID}"));
    s.read_exact(&mut [0; 1024]).unwrap();
    wait_for(&w, &cookie, "download");
    assert_eq!(stop("GET", ID, &cookie), 404);
    assert_eq!(stop("POST", ID, "x=1"), 403, "only from a page of this server");
    assert_eq!(progress(&w, &cookie)["phase"], "download");
    assert_eq!(stop("POST", ID, &cookie), 200);
    let mut rest = Vec::new();
    let _ = s.read_to_end(&mut rest);
    assert!(rest.len() < BIG && !rest.ends_with(b"\r\n0\r\n\r\n"), "not a whole answer: {}", rest.len());
    assert_eq!(progress(&w, &cookie)["phase"], "stopped");
    let end = Instant::now() + Duration::from_secs(10);
    while temporary(&w).is_some() {
        assert!(Instant::now() < end, "the temporary export stays");
        std::thread::sleep(Duration::from_millis(20));
    }
    export_of(&w, &cookie, &format!("chat=10&id={ID}"));
    wait_for(&w, &cookie, "done");
    assert_eq!(stop("POST", ID, &cookie), 200);
    assert_eq!(progress(&w, &cookie)["phase"], "done");
}

/// A file that goes away in the middle ends the download as a broken one, and the page hears which it was.
#[test]
fn a_file_lost_during_the_download_breaks_it_with_the_reason() {
    let (w, paths) = with_files(BIG);
    let cookie = w.cookie();
    let mut s = post(&w, &cookie, &format!("chat=10&id={ID}"));
    s.read_exact(&mut [0; 1024]).unwrap();
    std::fs::remove_file(paths.last().unwrap()).unwrap();
    let mut rest = Vec::new();
    let _ = s.read_to_end(&mut rest);
    assert!(!rest.ends_with(b"\r\n0\r\n\r\n"), "not a whole answer");
    let p = wait_for(&w, &cookie, "failed");
    assert!(p["error"].as_str().unwrap().starts_with("10/files/"), "{p}");
    assert_eq!(temporary(&w), None);
}

/// An export that cannot be made: the page that asks by the id stays and hears why, a plain form gets the error.
#[test]
fn an_export_that_fails_says_why() {
    let (w, paths) = with_files(10);
    let cookie = w.cookie();
    let ask = |body: &str| w.ask("POST", "/api/export", &[("Cookie", &cookie)], body);
    let (status, head, body) = ask(&format!("chat=nobody-of-this-name&id={ID}"));
    assert_eq!((status, body.as_str()), (204, ""), "{head}");
    assert!(head.contains("Cache-Control: no-store"), "{head}");
    let p = progress(&w, &cookie);
    assert!(p["phase"] == "failed" && p["error"].as_str().unwrap().contains("nobody-of-this-name"), "{p}");
    let (status, _, body) = ask("chat=nobody-of-this-name");
    assert!(status == 500 && body.contains("nobody-of-this-name"), "{status} {body}");
    std::fs::remove_file(&paths[0]).unwrap();
    let (status, _, _) = ask(&format!("chat=10&id={ID}"));
    assert_eq!((status, progress(&w, &cookie)["phase"].as_str()), (204, Some("failed")), "a file that is not there");
    assert_eq!(ask("chat=10&id=../x").0, 400);
    let (status, _, _) = w.ask("GET", "/api/export/ffffffffffffffffffffffffffffffff", &[("Cookie", &cookie)], "");
    assert_eq!(status, 404, "an id nobody sent");
    assert_eq!(temporary(&w), None);
}
