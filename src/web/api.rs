//! The API of the pages (spec 022 research R3): the MCP tools, run as `tools/call` runs them, so the pages
//! get the records of the commands and can call only what reads.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde_json::{Map, Value, json};

use super::http::Response;
use crate::cmd::SourceSpec;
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
}
