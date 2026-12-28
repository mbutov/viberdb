//! `POST /api/export` (spec 022 User Story 6, research R8): the `export` command into a private temporary
//! directory of the cache, streamed to the browser as a ZIP archive, the directory removed after the download or
//! when the browser goes away.

use super::Server;
use super::about::command;
use super::files::disposition;
use super::http::{self, Request, Response};
use super::zip;
use crate::base::paths;
use crate::cmd::Status;
use crate::mcp::sink::Page;

/// The fields of a form body, in order (a name may repeat).
fn fields(body: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(body)
        .split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            Some((http::decode(k)?, http::decode(v)?))
        })
        .collect()
}

/// A file name of letters, digits, `-` and `_`.
fn file_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    let n = n.trim_matches('_');
    if n.is_empty() { "chats".into() } else { n.chars().take(60).collect() }
}

/// The name of the one chat of an export (its `export.json`).
fn chat_name(dir: &std::path::Path) -> Option<String> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let text = std::fs::read_to_string(e.path().join("export.json")).ok()?;
        let v: serde_json::Value = serde_json::from_str(&text).ok()?;
        v["chat"].as_str().map(str::to_string)
    })
}

/// Removes the temporary exports a stopped server left behind (killed during a download): those older than a
/// day, so the export of another server running now stays.
pub fn sweep() {
    let Ok(dir) = std::fs::read_dir(paths::cache_dir()) else { return };
    let day = std::time::Duration::from_secs(24 * 3600);
    for e in dir.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > day);
        if old && e.file_name().to_string_lossy().starts_with("web-export-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// The export of the chats of the form (`chat`, repeatable; `since`, `until`; `deleted`).
pub fn export(server: &Server, req: &Request) -> Response {
    let form = fields(&req.body);
    let value = |k: &str| form.iter().find(|(n, v)| n == k && !v.trim().is_empty()).map(|(_, v)| v.trim().to_string());
    let chats: Vec<&str> = form.iter().filter(|(n, v)| n == "chat" && !v.is_empty()).map(|(_, v)| v.as_str()).collect();
    if chats.is_empty() {
        return Response::text(400, "no chat to export");
    }
    let cache = paths::cache_dir();
    if paths::create_private_dir(&cache).is_err() {
        return Response::text(500, "the cache directory cannot be made");
    }
    let tmp = match tempfile::Builder::new().prefix("web-export-").tempdir_in(&cache) {
        Ok(t) => t,
        Err(e) => return Response::text(500, &format!("no temporary directory: {e}")),
    };
    let dir = tmp.path().join("export");
    let dir_text = dir.to_string_lossy().to_string();
    let (since, until) = (value("since"), value("until"));
    let mut args = vec!["export", "-o", dir_text.as_str()];
    for (flag, v) in [("--since", &since), ("--until", &until)] {
        if let Some(v) = v {
            args.extend([flag, v.as_str()]);
        }
    }
    if value("deleted").is_some() {
        args.push("--deleted");
    }
    args.push("--");
    args.extend(chats.iter().copied());
    let cmd = match command(&args) {
        Ok(c) => c,
        Err(e) => return Response::text(400, e.trim()),
    };
    let mut page = Page::new(0, 1000, std::sync::Arc::default());
    match cmd.run(&server.ctx(), &mut page) {
        Ok(Status::Ok) => {}
        Ok(Status::Failed) => return Response::text(500, &page.notes.join("; ")),
        Err(e) => return Response::text(500, &e.to_string()),
    }
    let chat = if chats.len() == 1 { chat_name(&dir).unwrap_or_else(|| "chats".into()) } else { "chats".into() };
    let period = [since, until].into_iter().flatten().collect::<Vec<_>>().join("_");
    let name = format!(
        "{}{}.zip",
        file_name(&chat),
        if period.is_empty() { String::new() } else { format!("-{}", file_name(&period)) }
    );
    Response::stream("application/zip", move |w| {
        let r = zip::write_dir(&dir, w);
        // the export leaves with the download, also a cancelled one
        drop(tmp);
        r
    })
    .with("Content-Disposition", &disposition(false, &name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_with_repeated_names_and_safe_file_names() {
        let f = fields(b"chat=10&chat=%D0%A1%D0%B5%D0%BC%D1%8C%D1%8F&since=2025-01-01&until=&deleted=on");
        assert_eq!(f[1], ("chat".to_string(), "Семья".to_string()));
        assert_eq!(f.len(), 5);
        assert_eq!(file_name("Семья / друзья: 2025"), "Семья___друзья__2025");
        assert_eq!(file_name("../.."), "chats");
    }
}
