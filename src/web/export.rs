//! `POST /api/export` (spec 022 User Story 6, research R8): what the `export` command generates, made in a private
//! temporary directory of the cache, and the files of the messages, read where they are, streamed to the browser
//! as a ZIP archive; the directory is removed after the download or when the browser goes away.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::Server;
use super::files::disposition;
use super::http::{self, Request, Response};
use super::progress::Job;
use super::zip;
use crate::base::error::Error;
use crate::base::paths;
use crate::cmd::export;
use crate::mcp::sink::Page;

/// A file name of letters, digits, `-` and `_`.
pub(super) fn file_name(s: &str) -> String {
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

/// The archive to send: the directory of what the export generated, its files and those of the history, the name.
struct Archive {
    tmp: tempfile::TempDir,
    files: Vec<(String, PathBuf)>,
    name: String,
}

/// How often a running export looks whether the browser is still there.
const LOOK: Duration = Duration::from_millis(200);

/// The export of the chats of the form (`chat`, repeatable; `since`, `until`; `deleted`); with `id`, the page asks
/// by it how far the export is and shows its error.
pub fn export(server: &Server, req: &Request) -> Response {
    let form = http::form(&req.body);
    let id = form.iter().find(|(n, v)| n == "id" && !v.is_empty()).map(|(_, v)| v.as_str());
    let Some(job) = server.exports.start(id) else { return Response::text(400, "the id must be 32 hex digits") };
    let Archive { tmp, files, name } = match prepare(server, req, &form, &job) {
        Ok(a) => a,
        Err((status, e)) => return job.failed(status, &e),
    };
    let of = files.len();
    job.download(0, of);
    Response::stream("application/zip", move |w| {
        let r = zip::write(files, &mut job.writer(w), &mut |n| job.download(n, of));
        // what the export generated leaves with the download, also a cancelled one
        drop(tmp);
        job.end(&r);
        r
    })
    .with("Content-Disposition", &disposition(false, &name))
}

/// Makes what `export` generates in a temporary directory and finds the files of the messages; an error with its
/// status.
fn prepare(server: &Server, req: &Request, form: &[(String, String)], job: &Job) -> Result<Archive, (u16, String)> {
    let value = |k: &str| form.iter().find(|(n, v)| n == k && !v.trim().is_empty()).map(|(_, v)| v.trim().to_string());
    let chats: Vec<String> =
        form.iter().filter(|(n, v)| n == "chat" && !v.is_empty()).map(|(_, v)| v.clone()).collect();
    if chats.is_empty() {
        return Err((400, "no chat to export".into()));
    }
    let one = chats.len() == 1;
    let cache = paths::cache_dir();
    paths::create_private_dir(&cache).map_err(|e| (500, format!("the cache directory cannot be made: {e}")))?;
    let tmp = tempfile::Builder::new()
        .prefix("web-export-")
        .tempdir_in(&cache)
        .map_err(|e| (500, format!("no temporary directory: {e}")))?;
    let dir = tmp.path().join("export");
    let (since, until) = (value("since"), value("until"));
    let period = [&since, &until].into_iter().flatten().cloned().collect::<Vec<_>>().join("_");
    // `--until` is not included; the day chosen on the page is
    let until = until.map(|u| {
        let day = chrono::NaiveDate::parse_from_str(&u, "%Y-%m-%d").ok().and_then(|d| d.succ_opt());
        day.map_or(u, |d| d.to_string())
    });
    let params = export::Params {
        chats,
        output: dir.to_string_lossy().into_owned(),
        since,
        until,
        deleted: value("deleted").is_some(),
        force: false,
    };
    let mut looked = Instant::now();
    let mut step = |s| {
        if job.cancelled() {
            return Err(Error::Stopped);
        }
        job.messages(s);
        if looked.elapsed() >= LOOK {
            looked = Instant::now();
            if req.gone() {
                job.stopped();
                return Err(Error::Stopped);
            }
        }
        Ok(())
    };
    let mut page = Page::new(0, 1000, std::sync::Arc::default());
    let failed = |e: &dyn std::fmt::Display| (500, e.to_string());
    let (_, mut files) = export::plan(&server.ctx(), &params, &mut page, &mut step).map_err(|e| failed(&e))?;
    files.extend(zip::files(&dir).map_err(|e| failed(&e))?);
    if job.cancelled() {
        return Err(failed(&Error::Stopped));
    }
    let chat = one.then(|| chat_name(&dir)).flatten().unwrap_or_else(|| "chats".into());
    let period = if period.is_empty() { String::new() } else { format!("-{}", file_name(&period)) };
    Ok(Archive { tmp, files, name: format!("{}{period}.zip", file_name(&chat)) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_with_repeated_names_and_safe_file_names() {
        let f = http::form(b"chat=10&chat=%D0%A1%D0%B5%D0%BC%D1%8C%D1%8F&since=2025-01-01&until=&deleted=on");
        assert_eq!(f[1], ("chat".to_string(), "Семья".to_string()));
        assert_eq!(f.len(), 5);
        assert_eq!(file_name("Семья / друзья: 2025"), "Семья___друзья__2025");
        assert_eq!(file_name("../.."), "chats");
    }
}
