//! The routes of contracts/http.md: every request passes the guard first.

use super::Server;
use super::guard::{Access, refused};
use super::http::{Request, Response};
use super::{about, api, files as web_files};
use crate::setup::files;

/// The answer to a request.
pub fn route(server: &Server, req: &Request) -> Response {
    match server.check(req) {
        // a request from another site or for another host never reaches the login
        Access::Refused("session" | "key") => return login(server, req).unwrap_or_else(refused),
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
        _ if read && path.starts_with("/avatar/") => {
            web_files::avatar(server, &path["/avatar/".len()..], req.query.get("n"))
        }
        _ if read && path.starts_with("/api/avatars/") => web_files::kept_list(server, &path["/api/avatars/".len()..]),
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

/// The network mode (User Story 7, FR-016): without a session, the login page, its post and what it shows (the
/// styles and icons, no data); None for every other request.
fn login(server: &Server, req: &Request) -> Option<Response> {
    let g = server.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let password = g.password()?;
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    match req.path.as_str() {
        "/" if read => Some(login_page(false)),
        "/assets/app.css" | "/assets/favicon.svg" | "/assets/logo.svg" if read => {
            Some(asset(&req.path["/assets/".len()..]))
        }
        "/login" if req.method == "POST" => {
            let given = String::from_utf8_lossy(&req.body)
                .split('&')
                .find_map(|p| p.strip_prefix("password=").and_then(super::http::decode))
                .unwrap_or_default();
            let peer = req.peer.unwrap_or(std::net::IpAddr::from([0, 0, 0, 0]));
            if password.matches(&given) {
                server.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner).remove(&peer);
                return Some(g.session());
            }
            drop(g);
            let n = {
                let mut f = server.failures.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let n = f.entry(peer).or_insert(0);
                *n += 1;
                *n
            };
            // a wrong password: the next try of this address waits 1, 2, 4 ... 30 seconds (research R11)
            std::thread::sleep(std::time::Duration::from_secs((1u64 << (n - 1).min(5)).min(30)));
            Some(login_page(true))
        }
        _ => None,
    }
}

/// The login page; `wrong` after a wrong password.
fn login_page(wrong: bool) -> Response {
    let page = files::text("src/web/assets/login.html").map(std::borrow::Cow::into_owned).unwrap_or_default();
    let page = if wrong {
        page.replace("<!--wrong-->", "<p class=\"error\" role=\"alert\">Wrong password - Неверный пароль</p>")
    } else {
        page
    };
    Response::new(if wrong { 403 } else { 200 }, "text/html; charset=utf-8", page)
}
