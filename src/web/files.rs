//! `/file`, `/avatar` and `/api/avatars` (contracts/http.md, research R7): the file of a message or an avatar,
//! streamed, and the avatars a backup copy kept; a path never comes from the request.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Value, json};

use super::http::{Body, Request, Response};
use super::{Server, api};
use crate::cmd::web_files::{self, Kept};
use crate::mcp::sink::Page;

/// The content type of a file by its extension, and whether the browser may show it in place.
fn kind(path: &Path) -> (&'static str, bool) {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" => ("image/jpeg", true),
        "png" => ("image/png", true),
        "gif" => ("image/gif", true),
        "webp" => ("image/webp", true),
        "mp4" | "m4v" => ("video/mp4", true),
        "mov" => ("video/quicktime", true),
        "webm" => ("video/webm", true),
        "mp3" => ("audio/mpeg", true),
        "m4a" => ("audio/mp4", true),
        "ogg" | "oga" | "opus" => ("audio/ogg", true),
        "wav" => ("audio/wav", true),
        // everything else, SVG and HTML too, only as a download: a file of the history never runs in the page
        _ => ("application/octet-stream", false),
    }
}

/// A name for `Content-Disposition`: ASCII kept, the rest as `filename*` in UTF-8.
pub(super) fn disposition(inline: bool, name: &str) -> String {
    let ascii: String =
        name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' { c } else { '_' }).collect();
    let encoded: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }
        })
        .collect();
    let how = if inline { "inline" } else { "attachment" };
    format!("{how}; filename=\"{ascii}\"; filename*=UTF-8''{encoded}")
}

/// The type of an image by its first bytes (avatars have no extension).
fn sniff(path: &Path) -> &'static str {
    let mut head = [0u8; 12];
    let n = File::open(path).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
    match &head[..n] {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P'] => "image/webp",
        _ => "image/jpeg",
    }
}

/// The first and the last byte a `Range` header asks of a file of `size` bytes. None for the whole file (several
/// ranges, or one that cannot be read, are answered so: RFC 9110 14.2); an error when it is past the end.
fn range(header: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some((from, to)) = header.trim().strip_prefix("bytes=").and_then(|r| r.split_once('-')) else {
        return Ok(None);
    };
    let (from, to) = (from.trim(), to.trim());
    let end = size.saturating_sub(1);
    let asked = match (from.parse::<u64>(), to.parse::<u64>()) {
        (Ok(a), Ok(b)) if a <= b => (a, b.min(end)),
        (Ok(a), Err(_)) if to.is_empty() => (a, end),
        // the last N bytes
        (Err(_), Ok(n)) if from.is_empty() => (if n == 0 { size } else { size.saturating_sub(n) }, end),
        _ => return Ok(None),
    };
    if asked.0 >= size { Err(()) } else { Ok(Some(asked)) }
}

/// Sends a file, of the type its extension tells or of `image`; the part of it `Range` asks for: a player seeks by
/// it, and finds the index of a video at its end.
fn send(req: &Request, path: &Path, name: &str, image: Option<&'static str>) -> Response {
    let opened = File::open(path).and_then(|f| f.metadata().map(|m| (f, m.len())));
    let Ok((mut f, size)) = opened else { return Response::text(404, "not found") };
    let (content_type, inline) = image.map_or_else(|| kind(path), |t| (t, true));
    // `If-Range` names a version of the file, and none is given: the whole file then
    let header = req.header("range").filter(|_| req.header("if-range").is_none());
    let Ok(part) = header.map_or(Ok(None), |h| range(h, size)) else {
        return Response::text(416, "no such range").with("Content-Range", &format!("bytes */{size}"));
    };
    let (from, len) = part.map_or((0, size), |(a, b)| (a, b - a + 1));
    let body = Body::Sized(
        len,
        Box::new(move |w| {
            f.seek(SeekFrom::Start(from))?;
            std::io::copy(&mut f.take(len), w).map(|_| ())
        }),
    );
    let headers = vec![("Content-Type".into(), content_type.into())];
    let r = Response { status: if part.is_some() { 206 } else { 200 }, headers, body }
        .with("Accept-Ranges", "bytes")
        .with("Content-Disposition", &disposition(inline, name));
    match part {
        Some((a, b)) => r.with("Content-Range", &format!("bytes {a}-{b}/{size}")),
        None => r,
    }
}

pub(super) fn page() -> Page {
    Page::new(0, 1, Arc::new(AtomicBool::new(false)))
}

/// `GET /file?chat=C&ts=T&token=K[&thumb=1]`.
pub fn message(server: &Server, req: &Request) -> Response {
    let q = &req.query;
    let (Some(chat), Some(ts)) = (q.get("chat").and_then(|c| c.parse().ok()), q.get("ts").and_then(|t| t.parse().ok()))
    else {
        return Response::text(400, "chat and ts are needed");
    };
    let token = q.get("token").map_or("", String::as_str);
    let thumb = q.get("thumb").is_some_and(|t| t == "1");
    match web_files::message_file(&server.ctx(), &mut page(), (chat, ts, token), thumb) {
        Ok(Some((path, name))) => send(req, &path, &name, None),
        Ok(None) => Response::text(404, "not found"),
        Err(e) => Response::text(500, &e.to_string()),
    }
}

/// `chat/<id>` or `contact/<id>`.
fn avatar_of(rest: &str) -> Option<(&str, i64)> {
    let (what @ ("chat" | "contact"), id) = rest.split_once('/')? else { return None };
    Some((what, id.parse().ok()?))
}

/// The avatars the backup copy of the source kept of a chat or contact, oldest first (see `api::copy_source`);
/// none when there is no copy, or the copy of the config cannot be read.
fn kept(server: &Server, what: &str, id: i64) -> Result<Vec<Kept>, String> {
    let Some((source, own)) = api::copy_source(&server.api.source) else { return Ok(Vec::new()) };
    match web_files::kept_avatars(&crate::cmd::Ctx { source, cancel: None }, &mut page(), what, id) {
        Ok(list) => Ok(list),
        Err(e) if own => Err(e.to_string()),
        Err(_) => Ok(Vec::new()),
    }
}

/// The avatar of a chat or contact, and whether it is the last one the copy of the config kept: Viber often has no
/// file of an avatar on the disk any more. A copy that cannot be read gives none.
fn shown(server: &Server, what: &str, id: i64) -> Result<Option<(PathBuf, bool)>, String> {
    if let Some(path) = web_files::avatar(&server.ctx(), &mut page(), what, id).map_err(|e| e.to_string())? {
        return Ok(Some((path, false)));
    }
    let Some((source, false)) = api::copy_source(&server.api.source) else { return Ok(None) };
    let saved = web_files::avatar(&crate::cmd::Ctx { source, cancel: None }, &mut page(), what, id);
    Ok(saved.ok().flatten().map(|path| (path, true)))
}

/// How long the browser may keep an avatar, and the answer that there is none: the pages show the same faces
/// again and again, and a new avatar may appear a few minutes late.
const AVATAR_CACHE: &str = "private, max-age=600";

/// `GET /avatar/chat/<id>`, `GET /avatar/contact/<id>`; with `?n=N`, the N-th avatar the backup copy kept. The
/// browser keeps the answer for a while, but not another device of the network mode, nor an error.
pub fn avatar(server: &Server, req: &Request, rest: &str, n: Option<&String>) -> Response {
    let r = find_avatar(server, req, rest, n);
    if server.is_network() || !matches!(r.status, 200 | 404) {
        return r;
    }
    // the cookie differs from secret to secret: another history served on the same port later has other faces
    r.with("Cache-Control", AVATAR_CACHE).with("Vary", "Cookie")
}

fn find_avatar(server: &Server, req: &Request, rest: &str, n: Option<&String>) -> Response {
    let Some((what, id)) = avatar_of(rest) else { return Response::text(404, "not found") };
    let found = match n {
        Some(n) => {
            let Ok(n) = n.parse::<usize>() else { return Response::text(404, "not found") };
            kept(server, what, id).map(|list| n.checked_sub(1).and_then(|i| list.into_iter().nth(i)).map(|k| k.path))
        }
        None => shown(server, what, id).map(|found| found.map(|(path, _)| path)),
    };
    match found {
        Ok(Some(path)) => send(req, &path, &format!("{what}-{id}"), Some(sniff(&path))),
        Ok(None) => Response::text(404, "not found"),
        Err(e) => Response::text(500, &e),
    }
}

/// `GET /api/avatars/chat/<id>`, `GET /api/avatars/contact/<id>`: the avatars the backup copy kept besides the one
/// `/avatar/...` gives, each picture once, oldest first, as `{"avatars": [{"n", "added"}]}` (`n` for
/// `/avatar/...?n=`); with `"saved"`, the time `/avatar/...` was added, when it is the last one kept and not one
/// Viber has now.
pub fn kept_list(server: &Server, rest: &str) -> Response {
    let Some((what, id)) = avatar_of(rest) else { return Response::text(404, "not found") };
    match kept(server, what, id) {
        Ok(list) => {
            let now = shown(server, what, id).ok().flatten();
            let path = now.as_ref().map(|(path, _)| path.as_path());
            let avatars: Vec<Value> = web_files::earlier(&list, path)
                .into_iter()
                .map(|i| json!({"n": i + 1, "added": list[i].added}))
                .collect();
            let mut answer = json!({ "avatars": avatars });
            if let Some((path, true)) = &now
                && let Some(k) = list.iter().find(|k| k.path == *path)
            {
                answer["saved"] = json!(k.added);
            }
            Response::json(200, &answer)
        }
        Err(e) => Response::text(500, &e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_media_shows_in_place() {
        assert_eq!(kind(Path::new("a.JPG")), ("image/jpeg", true));
        assert_eq!(kind(Path::new("a.svg")), ("application/octet-stream", false));
        assert_eq!(kind(Path::new("a.html")), ("application/octet-stream", false));
        assert_eq!(kind(Path::new("noext")), ("application/octet-stream", false));
    }

    #[test]
    fn the_range_of_a_file() {
        for (header, want) in [
            ("bytes=0-", Ok(Some((0, 99)))),
            ("bytes=10-19", Ok(Some((10, 19)))),
            ("bytes=90-500", Ok(Some((90, 99)))),
            ("bytes=-10", Ok(Some((90, 99)))),
            ("bytes=-500", Ok(Some((0, 99)))),
            ("bytes=100-", Err(())),
            ("bytes=-0", Err(())),
            ("bytes=5-1", Ok(None)),
            ("bytes=0-1,5-6", Ok(None)),
            ("lines=0-1", Ok(None)),
            ("bytes=-", Ok(None)),
        ] {
            assert_eq!(range(header, 100), want, "{header}");
        }
        assert_eq!(range("bytes=0-", 0), Err(()));
    }

    #[test]
    fn a_name_in_the_header_cannot_break_it() {
        let d = disposition(false, "отчёт \"1\".pdf\r\nX: y");
        assert!(!d.contains('\r') && !d.contains('\n'), "{d}");
        assert!(d.starts_with("attachment; filename=\""), "{d}");
        assert!(d.contains("filename*=UTF-8''%D0%BE"), "{d}");
    }
}
