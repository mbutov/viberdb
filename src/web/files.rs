//! `/file` and `/avatar` (contracts/http.md, research R7): the file of a message or an avatar, streamed; a
//! path never comes from the request.

use std::fs::File;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::Server;
use super::http::{Request, Response};
use crate::cmd::web_files;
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

/// Streams a file, of the type its extension tells or of `image`.
fn send(path: &Path, name: &str, image: Option<&'static str>) -> Response {
    let Ok(mut f) = File::open(path) else { return Response::text(404, "not found") };
    let (content_type, inline) = image.map_or_else(|| kind(path), |t| (t, true));
    Response::stream(content_type, move |w| std::io::copy(&mut f, w).map(|_| ()))
        .with("Content-Disposition", &disposition(inline, name))
}

fn page() -> Page {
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
        Ok(Some((path, name))) => send(&path, &name, None),
        Ok(None) => Response::text(404, "not found"),
        Err(e) => Response::text(500, &e.to_string()),
    }
}

/// `GET /avatar/chat/<id>`, `GET /avatar/contact/<id>`.
pub fn avatar(server: &Server, rest: &str) -> Response {
    let Some((what @ ("chat" | "contact"), id)) = rest.split_once('/') else {
        return Response::text(404, "not found");
    };
    let Ok(id) = id.parse::<i64>() else { return Response::text(404, "not found") };
    match web_files::avatar(&server.ctx(), &mut page(), what, id) {
        Ok(Some(path)) => send(&path, &format!("{what}-{id}"), Some(sniff(&path))),
        Ok(None) => Response::text(404, "not found"),
        Err(e) => Response::text(500, &e.to_string()),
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
    fn a_name_in_the_header_cannot_break_it() {
        let d = disposition(false, "отчёт \"1\".pdf\r\nX: y");
        assert!(!d.contains('\r') && !d.contains('\n'), "{d}");
        assert!(d.starts_with("attachment; filename=\""), "{d}");
        assert!(d.contains("filename*=UTF-8''%D0%BE"), "{d}");
    }
}
