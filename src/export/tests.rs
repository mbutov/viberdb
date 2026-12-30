use std::collections::HashMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::base::error::Error;
use crate::history::fixtures::make_db;

/// A profile-like layout: the history with a text, a file found on disk, a file not downloaded, and a
/// message with markup and a hostile file name.
fn setup(root: &Path) -> (Data, Attachments) {
    let downloads = root.join("ViberDownloads");
    fs::create_dir_all(&downloads).unwrap();
    fs::write(downloads.join("a.jpg"), "jpeg").unwrap();
    let db = root.join("h.db");
    make_db(
        &db,
        &[
            ("hello <script>alert(1)</script> https://example.org/x", None, None),
            ("", Some(json!({"fileInfo": {"FileName": "a.jpg", "FileSize": 4}})), Some("/elsewhere/a.jpg")),
            ("", Some(json!({"fileInfo": {"FileName": "../../b.html"}})), Some("/elsewhere/b.html")),
        ],
    );
    let con = rusqlite::Connection::open(&db).unwrap();
    con.execute_batch(
        "create table Reactions(ReactionID INTEGER PRIMARY KEY, ChatID INT, MessageToken INT, ContactID INT,
                                ReactionType TEXT, TimeStamp INT, Token INT);
         insert into Reactions values (1, 10, 1001, 2, 'like', 1765000300000, 5001);",
    )
    .unwrap();
    drop(con);
    (Data::open(&db, None).unwrap(), Attachments::with_dirs(vec![downloads], root.join("Thumbnails")))
}

fn options<'a>(dir: &'a Path, force: bool) -> Options<'a> {
    Options {
        dir,
        since: None,
        until: None,
        deleted: false,
        force,
        now: "2026-12-24 12:00:00",
        keep_own: true,
        forget_in: &[],
    }
}

fn run_once(data: &Data, att: &Attachments, profile: Option<&Path>, o: &Options<'_>) -> Result<Summary> {
    let chats = vec![data.resolve_chat("10").unwrap()];
    let none = HashMap::new();
    let src = Source { data, attachments: Some(att), profile, account: "+375000000001", avatars: &none };
    run(&src, &chats, o, &mut |_| Ok(()))
}

#[test]
fn a_chat_is_exported_and_updated() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    let s = run_once(&data, &att, None, &options(&out, false)).unwrap();
    assert_eq!((s.chats, s.messages, s.files.files, s.files.missing, s.files.bytes), (1, 3, 1, 1, 4), "{s:?}");
    for f in ["index.html", "style.css", dir::MARKER, "10/index.html", "10/messages.jsonl", "10/export.json"] {
        assert!(out.join(f).is_file(), "{f}");
    }
    let lines: Vec<Value> = fs::read_to_string(out.join("10/messages.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 4, "three messages and a reaction");
    assert_eq!(lines[1]["status"], "file");
    let copy = lines[1]["file_path"].as_str().unwrap();
    assert!(copy.starts_with("10/files/") && copy.ends_with(".jpg"), "{copy}");
    assert_eq!(fs::read_to_string(out.join(copy)).unwrap(), "jpeg");
    assert_eq!(lines[2]["status"], "missing");
    let month = fs::read_dir(out.join("10"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .find(|n| n.len() == 12 && n.ends_with(".html"))
        .unwrap();
    let page = fs::read_to_string(out.join("10").join(month)).unwrap();
    assert!(!page.contains("<script>") && page.contains("&lt;script&gt;"), "markup is text");
    assert!(page.contains("rel=\"noreferrer noopener\""));
    assert!(page.contains("file not downloaded: ../../b.html"));
    assert!(page.contains("class=\"r\""), "the reaction under its message");
    let again = run_once(&data, &att, None, &options(&out, false)).unwrap();
    assert_eq!((again.files.files, again.files.already), (0, 1), "a copied file is not written again");
}

#[test]
fn the_directory_is_checked() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let profile = d.path().join("ViberPC");
    fs::create_dir_all(&profile).unwrap();
    let inside = profile.join("out");
    let err = run_once(&data, &att, Some(&profile), &options(&inside, true)).unwrap_err().to_string();
    assert!(err.contains("inside the Viber profile"), "{err}");
    assert!(!inside.exists());
    let busy = d.path().join("busy");
    fs::create_dir_all(&busy).unwrap();
    fs::write(busy.join("mine.txt"), "x").unwrap();
    let err = run_once(&data, &att, None, &options(&busy, false)).unwrap_err().to_string();
    assert!(err.contains("--force"), "{err}");
    run_once(&data, &att, None, &options(&busy, true)).unwrap();
    assert_eq!(fs::read_to_string(busy.join("mine.txt")).unwrap(), "x", "other files are left alone");
    run_once(&data, &att, None, &options(&busy, false)).unwrap();
}

#[cfg(unix)]
#[test]
fn the_export_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    run_once(&data, &att, None, &options(&out, false)).unwrap();
    let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&out), 0o700);
    assert_eq!(mode(&out.join("10/messages.jsonl")), 0o600);
    assert_eq!(mode(&out.join("index.html")), 0o600);
}

#[test]
fn a_repeated_run_keeps_what_viber_lost() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    run_once(&data, &att, None, &options(&out, false)).unwrap();
    // Viber downloads the missing file, and the photo is deleted for me (a message in the middle: the oldest
    // one would move the start of the source, and an older message is not counted as deleted)
    fs::write(d.path().join("ViberDownloads").join("b.html"), "<p>x</p>").unwrap();
    drop(data);
    let db = d.path().join("h.db");
    rusqlite::Connection::open(&db).unwrap().execute("delete from Events where Token = 1001", []).unwrap();
    let data = Data::open(&db, None).unwrap();
    fs::write(out.join("10").join("stale.jpg.part"), "half").unwrap();
    let s = run_once(&data, &att, None, &options(&out, false)).unwrap();
    assert_eq!((s.messages, s.files.files, s.files.already, s.files.missing), (3, 1, 0, 0), "{s:?}");
    let lines: Vec<Value> = fs::read_to_string(out.join("10/messages.jsonl"))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let photo = lines.iter().find(|l| l["token"] == 1001).unwrap();
    assert_eq!(photo["deleted_for"], "me", "{photo}");
    assert_eq!(photo["deleted_in_viber"], "2026-12-24 12:00:00");
    assert_eq!(photo["status"], "file", "the copy of a deleted message stays");
    assert!(lines.iter().find(|l| l["token"] == 1000).unwrap().get("deleted_for").is_none());
    let html = lines.iter().find(|l| l["token"] == 1002).unwrap();
    assert_eq!(html["status"], "file");
    assert!(html["file_path"].as_str().unwrap().ends_with(".html.txt"), "an active file is not a page: {html}");
    assert!(!out.join("10").join("stale.jpg.part").exists(), "an interrupted run leaves nothing behind");
}

#[test]
fn a_period_another_account_and_an_empty_period() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    let chats = vec![data.resolve_chat("10").unwrap()];
    // only the second message (one minute after T0)
    let t0 = crate::history::fixtures::T0;
    let o = Options { since: Some(t0 + 30_000), until: Some(t0 + 90_000), ..options(&out, false) };
    let none = HashMap::new();
    let src = Source { data: &data, attachments: Some(&att), profile: None, account: "+375000000001", avatars: &none };
    let s = run(&src, &chats, &o, &mut |_| Ok(())).unwrap();
    assert_eq!((s.messages, s.files.files), (1, 1));
    let mut notes = Vec::new();
    let later = Options { since: Some(t0 + 10_000_000), ..options(&out, false) };
    let s = run(&src, &chats, &later, &mut |e| {
        if let Event::Note(n) = e {
            notes.push(n.to_string());
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(s.messages, 1, "the export keeps what it had");
    assert!(notes.iter().any(|n| n.contains("no messages")), "{notes:?}");
    let other = Source { account: "+375000000009", ..src };
    let err = run(&other, &chats, &options(&out, false), &mut |_| Ok(())).unwrap_err().to_string();
    assert!(err.contains("another account"), "{err}");
}

#[test]
fn avatars_are_copied_and_shown() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let face = d.path().join("face");
    fs::write(&face, "jpeg").unwrap();
    // chat 10 is direct with Alice (contact 2): its picture is her avatar
    let avatars: HashMap<String, std::path::PathBuf> = [("contact-2".to_string(), face)].into_iter().collect();
    let src =
        Source { data: &data, attachments: Some(&att), profile: None, account: "+375000000001", avatars: &avatars };
    let out = d.path().join("export");
    run(&src, &[data.resolve_chat("10").unwrap()], &options(&out, false), &mut |_| Ok(())).unwrap();
    assert_eq!(fs::read_to_string(out.join("10/avatars/contact-2.jpg")).unwrap(), "jpeg");
    let index = fs::read_to_string(out.join("index.html")).unwrap();
    assert!(index.contains("<img class=\"ava\" src=\"10/avatars/contact-2.jpg\""), "{index}");
    let chat = fs::read_to_string(out.join("10/index.html")).unwrap();
    assert!(chat.contains("src=\"../10/avatars/contact-2.jpg\""), "{chat}");
}

#[test]
fn what_the_owner_deleted_leaves_the_export_where_the_policy_says() {
    // spec 020 FR-006: the photo deleted for the owner leaves the export with its copied file and no page
    // keeps it; the default keeps it marked (above)
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    run_once(&data, &att, None, &options(&out, false)).unwrap();
    let photo_file = |out: &Path| -> Option<String> {
        fs::read_to_string(out.join("10/messages.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .find(|l| l["token"] == 1001)
            .and_then(|l| l["file_path"].as_str().map(str::to_string))
    };
    let copied = photo_file(&out).expect("the photo is copied");
    assert!(out.join(&copied).is_file());
    drop(data);
    let db = d.path().join("h.db");
    rusqlite::Connection::open(&db).unwrap().execute("delete from Events where Token = 1001", []).unwrap();
    let data = Data::open(&db, None).unwrap();
    let chats = ["10".to_string()];
    let o = Options { forget_in: &chats, ..options(&out, false) };
    run_once(&data, &att, None, &o).unwrap();
    let text = fs::read_to_string(out.join("10/messages.jsonl")).unwrap();
    assert!(!text.lines().any(|l| serde_json::from_str::<Value>(l).unwrap()["token"] == 1001), "{text}");
    assert!(!out.join(&copied).exists(), "its copied file is gone");
    let name = copied.rsplit('/').next().unwrap();
    for e in fs::read_dir(out.join("10")).unwrap().flatten() {
        if e.path().extension().is_some_and(|x| x == "html") {
            assert!(!fs::read_to_string(e.path()).unwrap().contains(name), "{}", e.path().display());
        }
    }
}

#[test]
fn forget_rewrites_the_chat_of_an_export_without_the_messages() {
    // spec 020 FR-004: the text message leaves messages.jsonl and every page; --dry-run changes nothing
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    run_once(&data, &att, None, &options(&out, false)).unwrap();
    let holding = |text: &str| -> usize {
        let mut n = 0;
        for e in walk(&out) {
            if fs::read(&e).unwrap().windows(text.len()).any(|w| w == text.as_bytes()) {
                n += 1;
            }
        }
        n
    };
    assert!(holding("alert(1)") >= 2, "messages.jsonl and a page");
    let pick = |_: i64, m: &Message| m.token.as_i64() == Some(1000);
    let dry = forget(&out, &pick, true, "2026-12-25 12:00:00").unwrap();
    assert_eq!((dry.len(), dry[0].messages), (1, 1));
    assert!(holding("alert(1)") >= 2, "--dry-run changes nothing");
    forget(&out, &pick, false, "2026-12-25 12:00:00").unwrap();
    assert_eq!(holding("alert(1)"), 0, "no file of the export holds it");
    let text = fs::read_to_string(out.join("10/messages.jsonl")).unwrap();
    assert_eq!(text.lines().count(), 3, "the photo, the file and the reaction stay: {text}");
}

/// The archive of the web interface: what `run` writes, but the files of messages and the avatars listed where
/// they are; the steps tell how far it is, and an error of the listener stops it.
#[test]
fn a_plan_is_the_export_with_the_files_left_in_place() {
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let face = d.path().join("face.jpg");
    fs::write(&face, "face").unwrap();
    let avatars = HashMap::from([("contact-2".to_string(), face.clone())]);
    let src = Source { data: &data, attachments: Some(&att), profile: None, account: "+1", avatars: &avatars };
    let chats = [data.resolve_chat("10").unwrap()];
    let (whole, planned) = (d.path().join("whole"), d.path().join("planned"));
    let a = run(&src, &chats, &options(&whole, false), &mut |_| Ok(())).unwrap();
    let mut steps = Vec::new();
    let (b, files) = plan(&src, &chats, &options(&planned, false), &mut |e| {
        if let Event::Step(s) = e {
            steps.push(s);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!((a.messages, a.files), (b.messages, b.files));
    assert_eq!(files.len(), 2, "the photo and the avatar: {files:?}");
    assert!(files.iter().any(|(n, at)| n == "10/avatars/contact-2.jpg" && *at == face), "{files:?}");
    let named = |root: &Path| -> Vec<(String, Vec<u8>)> {
        let name = |p: &Path| p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        walk(root).iter().map(|p| (name(p), fs::read(p).unwrap())).collect()
    };
    let mut got = named(&planned);
    assert!(got.iter().all(|(n, _)| !files.iter().any(|(f, _)| f == n)), "no copy of the files");
    got.extend(files.iter().map(|(n, at)| (n.clone(), fs::read(at).unwrap())));
    let mut want = named(&whole);
    got.sort();
    want.sort();
    assert_eq!(got, want);
    let step = |done, of, pages, files| Step { chat: 1, chats: 1, done, of, pages, files };
    assert_eq!(steps.first(), Some(&step(0, 0, false, 0)));
    assert_eq!(steps.last(), Some(&step(4, 4, true, 1)));
    let stopped = plan(&src, &chats, &options(&d.path().join("no"), false), &mut |_| Err(Error::Stopped));
    assert!(matches!(stopped, Err(Error::Stopped)));
}

/// Every file under `dir`.
fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        } else {
            out.push(e.path());
        }
    }
    out
}

#[test]
fn only_its_own_part_files_are_removed() {
    // a directory of the user taken with --force: a download under way there is not an interrupted export
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("downloads");
    fs::create_dir_all(out.join("mysub")).unwrap();
    for f in ["firefox.iso.part", "mysub/b.part"] {
        fs::write(out.join(f), "half").unwrap();
    }
    run_once(&data, &att, None, &options(&out, true)).unwrap();
    assert!(out.join("firefox.iso.part").exists() && out.join("mysub/b.part").exists());
}

#[test]
fn a_damaged_list_of_messages_is_not_a_new_export() {
    // it may hold messages Viber has no more
    let d = tempfile::tempdir().unwrap();
    let (data, att) = setup(d.path());
    let out = d.path().join("export");
    run_once(&data, &att, None, &options(&out, false)).unwrap();
    let list = out.join("10/messages.jsonl");
    let mut bytes = fs::read(&list).unwrap();
    bytes[20] = 0xff;
    fs::write(&list, &bytes).unwrap();
    let err = run_once(&data, &att, None, &options(&out, false)).unwrap_err().to_string();
    assert!(err.contains("messages.jsonl") && err.contains("remove the file"), "{err}");
    assert_eq!(fs::read(&list).unwrap(), bytes);
}

#[test]
fn a_call_read_back_keeps_its_fields() {
    let line = json!({"type": "call", "ts": 1, "token": 5, "call_type": 1, "call_status": 6, "duration": 0});
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("m.jsonl"), line.to_string()).unwrap();
    let items = merge::previous(&d.path().join("m.jsonl")).unwrap();
    let r = record(&items[0]);
    assert_eq!(
        (&r["call_status"], &r["call_outcome"], &r["duration"]),
        (&json!(6), &json!("not_connected"), &json!(0))
    );
}
