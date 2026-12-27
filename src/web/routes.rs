//! The routes of contracts/http.md: every request passes the guard first.

use super::Server;
use super::api;
use super::guard::{Access, refused};
use super::http::{Request, Response};

/// The pages, styles and scripts carried in the binary (FR-018): name, type, content.
const ASSETS: &[(&str, &str, &str)] = &[
    ("app.css", "text/css; charset=utf-8", include_str!("assets/app.css")),
    ("app.js", "text/javascript; charset=utf-8", include_str!("assets/app.js")),
];
const INDEX: &str = include_str!("assets/index.html");

/// The answer to a request.
pub fn route(server: &Server, req: &Request) -> Response {
    match server.guard.check(req) {
        Access::Refused(_) => return refused(),
        Access::Key => return server.guard.session(),
        Access::Allowed => {}
    }
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    let path = req.path.as_str();
    match path {
        "/" if read => Response::new(200, "text/html; charset=utf-8", INDEX),
        "/api/tools" if read => api::tools(),
        _ if read && path.starts_with("/assets/") => asset(&path["/assets/".len()..]),
        _ if req.method == "POST" && path.starts_with("/api/call/") => {
            server.api.call(&path["/api/call/".len()..], &req.body)
        }
        "/" | "/api/tools" => Response::text(405, "method not allowed"),
        _ => Response::text(404, "not found"),
    }
}

fn asset(name: &str) -> Response {
    match ASSETS.iter().find(|(n, _, _)| *n == name) {
        Some((_, kind, text)) => Response::new(200, kind, *text),
        None => Response::text(404, "not found"),
    }
}
