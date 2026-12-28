//! What the pages show about viberdb itself (spec 022 User Story 9): the version, the site, a newer release
//! when the update check saw one, and the upgrade in place (the owner's request of 2026-12-27).

use std::sync::atomic::Ordering;

use clap::{FromArgMatches, Subcommand};
use serde_json::json;

use super::Server;
use super::http::Response;
use crate::base::config;
use crate::cmd::{Command, Ctx, Status};
use crate::mcp::sink::Page;
use crate::setup::{self, update};

/// The site of viberdb.
pub const SITE: &str = "https://mbutov.github.io/viberdb/";

/// `GET /api/about`: the version, the site, the newer release (or null), how this viberdb is updated. A check
/// for a release that is due starts here too: the server may run for days.
pub fn about(server: &Server) -> Response {
    let (cfg, _) = config::load();
    let mark = update::Mark::load();
    let now = chrono::Utc::now().timestamp();
    if update::due(&cfg, &mark, now) {
        std::thread::spawn(move || update::check(now));
    }
    let npm = setup::current_exe().is_ok_and(|exe| setup::from_npm(&exe));
    let latest = mark.newer().filter(|_| update::enabled(&cfg));
    Response::json(
        200,
        &json!({
            "version": env!("CARGO_PKG_VERSION"),
            "site": SITE,
            "latest": latest,
            "upgrade": if npm { "npm" } else { "here" },
            "npm_command": setup::NPM_UPDATE,
            "source": match server.api.source.at {
                crate::cmd::At::Live => "live",
                crate::cmd::At::Backup(_) => "backup",
                crate::cmd::At::Plain(_) => "plain",
            },
            "service": server.kept,
        }),
    )
}

/// A command of viberdb from its arguments (the same clap definitions as the command line).
pub(super) fn command(args: &[&str]) -> Result<Command, String> {
    let app = Command::augment_subcommands(clap::Command::new("viberdb"));
    let argv = std::iter::once("viberdb").chain(args.iter().copied());
    let m = app.try_get_matches_from(argv).map_err(|e| e.to_string())?;
    Command::from_arg_matches(&m).map_err(|e| e.to_string())
}

/// `POST /api/upgrade`: `viberdb upgrade` in this process; when the binary changed, the server starts it on the
/// same port with the same secret and the page reloads (FR-022).
pub fn upgrade(server: &Server) -> Response {
    let command = match command(&["upgrade"]) {
        Ok(c) => c,
        Err(e) => return Response::json(500, &json!({"error": e})),
    };
    let mut page = Page::new(0, 10, std::sync::Arc::default());
    let ctx = Ctx { source: server.api.source.clone(), cancel: None };
    match command.run(&ctx, &mut page) {
        Ok(Status::Ok) => {
            let line = page.lines.join("\n");
            let changed = line.contains(" -> ");
            if changed {
                server.restart.store(true, Ordering::SeqCst);
            }
            Response::json(200, &json!({"changed": changed, "text": line}))
        }
        Ok(Status::Failed) => Response::json(500, &json!({"error": page.notes.join("; ")})),
        Err(e) => Response::json(500, &json!({"error": e.to_string()})),
    }
}
