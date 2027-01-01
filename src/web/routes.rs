//! The routes of contracts/http.md: every request passes the guard first.

use super::Server;
use super::guard::{Access, refused};
use super::http::{Request, Response};
use super::{about, api, contacts, files as web_files};
use crate::cmd::contacts::FileFormat;
use crate::setup::files;

/// The answer to a request.
pub fn route(server: &Server, req: &Request) -> Response {
    if let Some(r) = server.local(req) {
        return r;
    }
    match server.check(req) {
        Access::Refused(why) => return no_access(server, req, why),
        Access::Key => return server.session(),
        Access::Allowed => {}
    }
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    let path = req.path.as_str();
    match path {
        "/" if read => server.renewed(asset("index.html")),
        "/api/tools" if read => api::tools(),
        "/api/about" if read => about::about(server),
        "/api/state" if read => server.api.state(req.query.get("since").and_then(|s| s.parse().ok()), req),
        "/api/upgrade" if req.method == "POST" => about::upgrade(server),
        "/api/export" if req.method == "POST" => super::export::export(server, req),
        "/favicon.ico" if read => asset("favicon.svg"),
        _ if read && path.starts_with("/assets/") => asset(&path["/assets/".len()..]),
        "/contacts.vcf" if read => contacts::download(server, req, FileFormat::Vcard),
        "/contacts.csv" if read => contacts::download(server, req, FileFormat::Csv),
        "/file" if read => web_files::message(server, req),
        "/" | "/api/tools" => Response::text(405, "method not allowed"),
        _ => route_with_id(server, req, read),
    }
}

/// The answer to a request the guard refused: the login page of the network mode, how to get in, or no data.
fn no_access(server: &Server, req: &Request, why: &str) -> Response {
    match why {
        // a request from another site or for another host never reaches the login
        "session" | "key" => login(server, req).or_else(|| how_to_enter(server, req)).unwrap_or_else(refused),
        "cross-site" if req.path == "/" => Response::text(
            403,
            "access refused: this link was opened from another site; copy it into the address bar of the browser",
        ),
        _ => refused(),
    }
}

/// The routes whose path ends with an id or a name.
fn route_with_id(server: &Server, req: &Request, read: bool) -> Response {
    let after = |prefix: &str| req.path.strip_prefix(prefix);
    if let Some(tool) = after("/api/call/").filter(|_| req.method == "POST") {
        return server.api.call(tool, req);
    }
    if let Some(id) = after("/api/export/").and_then(|p| p.strip_suffix("/stop")).filter(|_| req.method == "POST") {
        return server.exports.stop(id);
    }
    let answer = if !read {
        None
    } else if req.path == "/login" {
        // the address the login page once posted to, or a tab logged in meanwhile
        Some(Response::text(303, "").with("Location", "/"))
    } else if let Some(rest) = after("/avatar/") {
        Some(web_files::avatar(server, req, rest, req.query.get("n")))
    } else if let Some(rest) = after("/api/avatars/") {
        Some(web_files::kept_list(server, rest))
    } else {
        after("/api/export/").map(|id| server.exports.answer(id))
    };
    answer.unwrap_or_else(|| Response::text(404, "not found"))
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

/// What a page shown without a session needs: the styles and the icons, no data.
fn open_asset(path: &str) -> Option<Response> {
    let name = path.strip_prefix("/assets/")?;
    matches!(name, "app.css" | "favicon.svg" | "logo.svg").then(|| asset(name))
}

/// Without a session the page says how to get one (FR-034): the bookmark opened on a computer where the browser was
/// never let in; None for every other request and in the network mode, which has its login page.
fn how_to_enter(server: &Server, req: &Request) -> Option<Response> {
    if !matches!(req.method.as_str(), "GET" | "HEAD") || server.is_network() {
        return None;
    }
    if req.path != "/" {
        return open_asset(&req.path);
    }
    let page = files::text("src/web/assets/enter.html")?.into_owned();
    // the address is a bookmark only where the browser keeps the session
    let page = if server.is_lasting() { page.replace("<p hidden>", "<p>") } else { page };
    Some(Response::new(403, "text/html; charset=utf-8", page))
}

/// The network mode (User Story 7, FR-016): without a session, the login page, its post and what it shows (the
/// styles and icons, no data); None for every other request.
fn login(server: &Server, req: &Request) -> Option<Response> {
    let g = server.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let password = g.password()?;
    let read = matches!(req.method.as_str(), "GET" | "HEAD");
    match req.path.as_str() {
        "/" if read => Some(login_page(None)),
        "/login" if read => Some(Response::text(303, "").with("Location", "/")),
        // the page posts to its own address: what it names after "#" stays, and a reload shows the page again
        "/" | "/login" if req.method == "POST" => {
            let given = super::http::form(&req.body)
                .into_iter()
                .find(|(k, _)| k == "password")
                .map(|(_, v)| v)
                .unwrap_or_default();
            let now = std::time::Instant::now();
            let mut throttle = server.throttle.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            // during the wait after a wrong password no password is checked, the right one neither
            let wait = throttle.wait(now);
            if wait > 0 {
                return Some(login_page(Some(wait)));
            }
            if password.matches(&given) {
                throttle.passed();
                return Some(g.session());
            }
            throttle.failed(now);
            Some(login_page(Some(throttle.wait(now))))
        }
        path if read => open_asset(path),
        _ => None,
    }
}

/// The login page; after a wrong password, with the seconds until the next one is checked.
fn login_page(wait: Option<u64>) -> Response {
    let page = files::text("src/web/assets/login.html").map(std::borrow::Cow::into_owned).unwrap_or_default();
    let page = match wait {
        Some(s) => page.replace(
            "<!--wrong-->",
            &format!(
                "<p class=\"error\" role=\"alert\">Wrong password, the next try in {s} s - Неверный пароль, \
                 следующая попытка через {s} с</p>"
            ),
        ),
        None => page,
    };
    Response::new(if wait.is_some() { 403 } else { 200 }, "text/html; charset=utf-8", page)
}
