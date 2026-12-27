//! The routes of contracts/http.md: every request passes the guard first.

use super::Server;
use super::guard::{Access, refused};
use super::http::{Request, Response};
use super::{about, api, files as web_files};
use crate::setup::files;

/// The answer to a request.
pub fn route(server: &Server, req: &Request) -> Response {
    match server.check(req) {
        Access::Refused(_) => return refused(),
        Access::Key => return server.session(),
        Access::Allowed => {}
    }
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    let path = req.path.as_str();
    match path {
        "/" if read => asset("index.html"),
        "/api/tools" if read => api::tools(),
        "/api/about" if read => about::about(server),
        "/api/state" if read => server.api.state(req.query.get("since").and_then(|s| s.parse().ok())),
        "/api/upgrade" if req.method == "POST" => about::upgrade(server),
        "/api/export" if req.method == "POST" => super::export::export(server, req),
        "/favicon.ico" if read => asset("favicon.svg"),
        _ if read && path.starts_with("/assets/") => asset(&path["/assets/".len()..]),
        "/file" if read => web_files::message(server, req),
        _ if read && path.starts_with("/avatar/") => web_files::avatar(server, &path["/avatar/".len()..]),
        _ if req.method == "POST" && path.starts_with("/api/call/") => {
            server.api.call(&path["/api/call/".len()..], &req.body)
        }
        "/" | "/api/tools" => Response::text(405, "method not allowed"),
        _ => Response::text(404, "not found"),
    }
}

/// A file the binary carries (FR-018, `setup::files`): the pages of `src/web/assets/` and the icons of the site;
/// only plain names, so no other carried file is reachable.
fn asset(name: &str) -> Response {
    let path = match name {
        "favicon.svg" | "logo.svg" => format!("docs/en/assets/{name}"),
        _ if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') => {
            format!("src/web/assets/{name}")
        }
        _ => return Response::text(404, "not found"),
    };
    let kind = match name.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        _ => return Response::text(404, "not found"),
    };
    match files::text(&path) {
        Some(text) => Response::new(200, kind, text.into_owned()),
        None => Response::text(404, "not found"),
    }
}
