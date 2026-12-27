//! The routes of contracts/http.md: every request passes the guard first.

use super::Server;
use super::guard::{Access, refused};
use super::http::{Request, Response};
use super::{about, api, files};

/// The pages, styles and scripts carried in the binary (FR-018): name, type, content.
const ASSETS: &[(&str, &str, &str)] = &[
    // the icons of the site (docs/en/assets), the same in both languages
    ("favicon.svg", "image/svg+xml", include_str!("../../docs/en/assets/favicon.svg")),
    ("logo.svg", "image/svg+xml", include_str!("../../docs/en/assets/logo.svg")),
    ("app.css", "text/css; charset=utf-8", include_str!("assets/app.css")),
    ("app.js", "text/javascript; charset=utf-8", include_str!("assets/app.js")),
    ("i18n.js", "text/javascript; charset=utf-8", include_str!("assets/i18n.js")),
    ("chats.js", "text/javascript; charset=utf-8", include_str!("assets/chats.js")),
    ("messages.js", "text/javascript; charset=utf-8", include_str!("assets/messages.js")),
    ("search.js", "text/javascript; charset=utf-8", include_str!("assets/search.js")),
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
        "/api/about" if read => about::about(),
        "/api/upgrade" if req.method == "POST" => about::upgrade(server),
        "/favicon.ico" if read => asset("favicon.svg"),
        _ if read && path.starts_with("/assets/") => asset(&path["/assets/".len()..]),
        "/file" if read => files::message(server, req),
        _ if read && path.starts_with("/avatar/") => files::avatar(server, &path["/avatar/".len()..]),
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
