//! The API of the pages (spec 022 research R3): the MCP tools, run as `tools/call` runs them, so the pages
//! get the records of the commands and can call only what reads.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use super::http::Response;
use crate::base::config;
use crate::cmd::{At, SourceSpec};
use crate::mcp::{self, Ran};

/// The source of the run and the `--refresh` the first call takes.
pub struct Api {
    pub source: SourceSpec,
    pub refresh: AtomicBool,
}

/// `GET /api/tools`: the tools with their input schemas.
pub fn tools() -> Response {
    Response::json(200, &json!({"tools": mcp::tools::list()}))
}

impl Api {
    /// `POST /api/call/<tool>` with the JSON arguments of the tool (data-model.md, "API answer").
    pub fn call(&self, tool: &str, body: &[u8]) -> Response {
        let args = match serde_json::from_slice::<Value>(body) {
            _ if body.iter().all(u8::is_ascii_whitespace) => Map::new(),
            Ok(Value::Object(m)) => m,
            _ => return Response::json(400, &json!({"error": "the arguments must be a JSON object"})),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        match mcp::run_tool(&self.source, &self.refresh, tool, &args, &cancel) {
            Ran::Refused(e) => Response::json(400, &json!({"error": e})),
            Ran::Error(e) => Response::json(500, &json!({"error": e})),
            Ran::Done { page, call, failed } => Response::json(
                200,
                &json!({
                    "records": page.records,
                    "next": mcp::next(tool, &page, &call),
                    "notes": page.notes,
                    "cursor": page.cursor,
                    "failed": failed,
                }),
            ),
        }
    }

    /// Whether the source can be read: the error of `chats` when it cannot (checked before the server starts;
    /// the first call also syncs the cache, so the first page opens fast).
    pub fn check(&self) -> Option<String> {
        let cancel = Arc::new(AtomicBool::new(false));
        let mut one = Map::new();
        one.insert("page".into(), 1.into());
        match mcp::run_tool(&self.source, &self.refresh, "chats", &one, &cancel) {
            Ran::Refused(e) | Ran::Error(e) => Some(e),
            Ran::Done { page, failed: true, .. } => Some(page.notes.join("; ")),
            Ran::Done { .. } => None,
        }
    }

    /// `GET /api/state[?since=T]` (data-model.md "State answer", research R4, R9): the `info` record of the source
    /// and, for a profile, of the backup copy of the config; `changed`, the time (ms) the copy last changed. With
    /// `since`, waits up to a minute for the copy to change after T.
    pub fn state(&self, since: Option<i64>) -> Response {
        let copy_dir = copy_dir(&self.source);
        let manifest = copy_dir.as_ref().map(|d| d.join("viberdb-backup.json"));
        if let (Some(since), Some(m)) = (since, &manifest) {
            let end = Instant::now() + Duration::from_secs(60);
            while changed(m) <= since && Instant::now() < end && !crate::base::interrupt::stop_asked() {
                std::thread::sleep(Duration::from_secs(2));
            }
        }
        let info = Self::info(&self.source);
        let copy = match (&self.source.at, &copy_dir) {
            (At::Backup(_), _) | (_, None) => Value::Null,
            (_, Some(dir)) => Self::info(&backup_source(&self.source, dir)),
        };
        let changed = manifest.as_deref().map_or(0, changed);
        Response::json(200, &json!({"info": info, "copy": copy, "changed": changed}))
    }

    /// The `info` record of a source (null when it cannot be read).
    fn info(source: &SourceSpec) -> Value {
        let cancel = Arc::new(AtomicBool::new(false));
        match mcp::run_tool(source, &AtomicBool::new(false), "info", &Map::new(), &cancel) {
            Ran::Done { page, .. } => page.records.into_iter().next().unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }
}

/// The backup copy of a source: the source itself when it is one, else the copy of the config.
fn copy_dir(source: &SourceSpec) -> Option<PathBuf> {
    match &source.at {
        At::Backup(dir) => Some(dir.clone()),
        _ => config::load().0.backup_dir.map(crate::base::paths::abspath),
    }
}

/// The backup copy of a source as a source (see `copy_dir`), and whether it is the source itself.
pub(super) fn copy_source(source: &SourceSpec) -> Option<(SourceSpec, bool)> {
    let own = matches!(source.at, At::Backup(_));
    copy_dir(source).map(|dir| (if own { source.clone() } else { backup_source(source, &dir) }, own))
}

/// The copy in `dir` as a source, with the account of `source`.
fn backup_source(source: &SourceSpec, dir: &Path) -> SourceSpec {
    let mut s = source.clone();
    s.at = At::Backup(PathBuf::from(dir));
    s.profile = None;
    s
}

/// The time (ms) a file last changed, 0 when it is not there.
fn changed(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0))
}
