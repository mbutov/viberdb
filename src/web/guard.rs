//! Who may read the history through the server (spec 022 research R5): the secret of the run, the session
//! cookie derived from it, the checks of every request and the headers of every response.

use std::net::SocketAddr;

use sha2::{Digest, Sha256};

use super::http::{Request, Response};
use crate::base::error::{Result, fail};

/// The name of the session cookie of a server on `port`: browsers send the cookies of a host to every port of
/// it, so two servers at once (two terminals) would overwrite one name.
fn cookie_name(port: u16) -> String {
    format!("vdb_{port}")
}

/// What a request may do.
#[derive(Debug, PartialEq, Eq)]
pub enum Access {
    /// it has the session
    Allowed,
    /// it brings the right key: give it the session
    Key,
    /// refused, with the reason (for tests and the log, never for the page)
    Refused(&'static str),
}

/// The secret and the addresses of one server run (data-model.md, `Server run`).
pub struct Guard {
    secret: String,
    /// the network mode (User Story 7): any host name on the port, a password for a session
    password: Option<Password>,
    /// the name and the value of the session cookie
    name: String,
    cookie: String,
    hosts: Vec<String>,
    port: u16,
}

/// The password of the network mode, kept as a salted hash (research R11).
pub struct Password {
    salt: String,
    hash: String,
}

impl Password {
    pub fn new(text: &str) -> Result<Password> {
        let salt = new_secret()?;
        Ok(Password { hash: Self::hash_of(&salt, text), salt })
    }

    fn hash_of(salt: &str, text: &str) -> String {
        hex(&Sha256::digest(format!("{salt}:{text}").as_bytes()))
    }

    /// Whether `text` is the password (compared in constant time).
    pub fn matches(&self, text: &str) -> bool {
        same(&self.hash, &Self::hash_of(&self.salt, text))
    }
}

/// 32 random bytes of the system, in hex.
pub fn new_secret() -> Result<String> {
    let mut b = [0u8; 32];
    if getrandom::fill(&mut b).is_err() {
        return fail("the system gave no random bytes for the secret");
    }
    Ok(hex(&b))
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Equal strings, compared in a time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

impl Guard {
    /// The guard of a server listening on `addr` (a loopback address takes `localhost` too).
    pub fn new(secret: String, addr: SocketAddr) -> Guard {
        let port = addr.port();
        let mut hosts = vec![addr.to_string()];
        if addr.ip().is_loopback() {
            hosts.extend([format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")]);
        }
        hosts.dedup();
        let cookie = hex(&Sha256::digest(format!("viberdb web session {secret}").as_bytes()));
        Guard { secret, password: None, name: cookie_name(port), cookie, hosts, port }
    }

    /// The guard of the network mode: the password gives a session, any host name on the port is taken (the
    /// address a phone uses is not known here; the password and the origin check protect instead).
    pub fn with_password(mut self, password: Password) -> Guard {
        self.password = Some(password);
        self
    }

    /// The password of the network mode, when there is one.
    pub fn password(&self) -> Option<&Password> {
        self.password.as_ref()
    }

    /// Whether `host` is one this server answers.
    fn host_ok(&self, host: &str) -> bool {
        if self.password.is_some() {
            return host.rsplit_once(':').is_some_and(|(_, p)| p == self.port.to_string());
        }
        self.hosts.iter().any(|x| x.eq_ignore_ascii_case(host))
    }

    /// Whether this guard holds `secret`.
    pub fn has_secret(&self, secret: &str) -> bool {
        same(&self.secret, secret)
    }

    /// The link that opens a session.
    pub fn link(&self) -> String {
        // a server on every address (0.0.0.0) is opened here through the loopback address
        let host = if self.hosts[0].starts_with("0.0.0.0:") || self.hosts[0].starts_with("[::]:") {
            format!("127.0.0.1:{}", self.port)
        } else {
            self.hosts[0].clone()
        };
        format!("http://{host}/?key={}", self.secret)
    }

    /// The checks of research R5, in order: the host, where the request comes from, the key or the session.
    pub fn check(&self, req: &Request) -> Access {
        let Some(host) = req.header("host").filter(|h| self.host_ok(h)) else {
            return Access::Refused("host");
        };
        // same-site is another port of the same host (a page on localhost:3000 for this localhost:4000): its
        // pictures carry the cookie and no Origin
        if req.header("sec-fetch-site").is_some_and(|s| s != "same-origin" && s != "none") {
            return Access::Refused("cross-site");
        }
        if let Some(origin) = req.header("origin")
            && !origin.eq_ignore_ascii_case(&format!("http://{host}"))
        {
            return Access::Refused("origin");
        }
        if let Some(key) = req.query.get("key") {
            return if req.path == "/" && same(key, &self.secret) { Access::Key } else { Access::Refused("key") };
        }
        match req.cookie(&self.name) {
            Some(c) if same(c, &self.cookie) => Access::Allowed,
            _ => Access::Refused("session"),
        }
    }

    /// The answer to the right key: the session and the page without the key in the address.
    pub fn session(&self) -> Response {
        Response::text(303, "")
            .with("Location", "/")
            .with("Set-Cookie", &format!("{}={}; HttpOnly; SameSite=Strict; Path=/", self.name, self.cookie))
    }
}

/// The answer to a refused request: no data.
pub fn refused() -> Response {
    Response::text(403, "access refused: open the link viberdb printed")
}

/// The headers every response carries.
pub fn secure(r: Response) -> Response {
    r.with(
        "Content-Security-Policy",
        "default-src 'self'; img-src 'self' blob: data:; media-src 'self'; style-src 'self'; script-src 'self'; \
         frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
    )
    .with("X-Content-Type-Options", "nosniff")
    // not no-referrer: with it a browser sends `Origin: null` with a plain form (the export), and the origin check
    // refuses it; same-origin keeps the origin for this server and sends nothing to other sites
    .with("Referrer-Policy", "same-origin")
    .with("X-Frame-Options", "DENY")
    .with("Cache-Control", "no-store")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::new("ab".repeat(32), "127.0.0.1:4000".parse().unwrap())
    }

    fn req(path: &str, headers: &[(&str, &str)]) -> Request {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        Request {
            method: "GET".into(),
            path: path.into(),
            query: super::super::http::form(query.as_bytes()).into_iter().collect(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            body: Vec::new(),
            peer: None,
        }
    }

    #[test]
    fn the_key_gives_a_session_and_the_session_gets_in() {
        let g = guard();
        let key = format!("/?key={}", "ab".repeat(32));
        assert_eq!(g.link(), format!("http://127.0.0.1:4000{key}"));
        assert_eq!(g.check(&req(&key, &[("host", "127.0.0.1:4000")])), Access::Key);
        let set = g.session().headers.into_iter().find(|(k, _)| k == "Set-Cookie").unwrap().1;
        assert!(set.contains("HttpOnly") && set.contains("SameSite=Strict"), "{set}");
        let cookie = set.split(';').next().unwrap().to_string();
        for host in ["127.0.0.1:4000", "localhost:4000", "LOCALHOST:4000", "[::1]:4000"] {
            let r = req("/api/tools", &[("host", host), ("cookie", &cookie)]);
            assert_eq!(g.check(&r), Access::Allowed, "{host}");
        }
        let same_origin = req(
            "/api/call/chats",
            &[
                ("host", "127.0.0.1:4000"),
                ("cookie", &cookie),
                ("origin", "http://127.0.0.1:4000"),
                ("sec-fetch-site", "same-origin"),
            ],
        );
        assert_eq!(g.check(&same_origin), Access::Allowed);
    }

    #[test]
    fn every_other_request_is_refused() {
        let g = guard();
        let cookie = format!("{}={}", g.name, g.cookie);
        let h = "127.0.0.1:4000";
        type Case<'a> = (&'static str, Vec<(&'static str, &'a str)>, &'static str);
        let cases: Vec<Case<'_>> = vec![
            ("/api/tools", vec![("host", h)], "session"),
            ("/api/tools", vec![("host", h), ("cookie", "vdb=00")], "session"),
            ("/?key=00", vec![("host", h)], "key"),
            ("/api/tools", vec![("cookie", &cookie)], "host"),
            ("/api/tools", vec![("host", "evil.example:4000"), ("cookie", &cookie)], "host"),
            ("/api/tools", vec![("host", "127.0.0.1:4001"), ("cookie", &cookie)], "host"),
            ("/api/tools", vec![("host", h), ("cookie", &cookie), ("origin", "http://evil.example")], "origin"),
            ("/api/tools", vec![("host", h), ("cookie", &cookie), ("origin", "null")], "origin"),
            ("/api/tools", vec![("host", h), ("cookie", &cookie), ("sec-fetch-site", "same-site")], "cross-site"),
            ("/api/tools", vec![("host", h), ("cookie", &cookie), ("sec-fetch-site", "cross-site")], "cross-site"),
        ];
        for (path, headers, why) in &cases {
            assert_eq!(g.check(&req(path, headers)), Access::Refused(why), "{path} {headers:?}");
        }
        let key_elsewhere = format!("/api/tools?key={}", "ab".repeat(32));
        assert_eq!(g.check(&req(&key_elsewhere, &[("host", h)])), Access::Refused("key"));
    }

    #[test]
    fn two_servers_at_once_keep_their_sessions() {
        let a = Guard::new("ab".repeat(32), "127.0.0.1:4000".parse().unwrap());
        let b = Guard::new("cd".repeat(32), "127.0.0.1:4001".parse().unwrap());
        // the browser sends the cookies of both servers to each
        let both = format!("{}={}; {}={}", a.name, a.cookie, b.name, b.cookie);
        assert_eq!(a.check(&req("/api/tools", &[("host", "127.0.0.1:4000"), ("cookie", &both)])), Access::Allowed);
        assert_eq!(b.check(&req("/api/tools", &[("host", "127.0.0.1:4001"), ("cookie", &both)])), Access::Allowed);
        let only_b = format!("{}={}", b.name, b.cookie);
        let r = req("/api/tools", &[("host", "127.0.0.1:4000"), ("cookie", &only_b)]);
        assert_eq!(a.check(&r), Access::Refused("session"));
    }

    #[test]
    fn the_network_mode_takes_any_host_on_its_port_and_a_password() {
        let g =
            Guard::new("ab".repeat(32), "0.0.0.0:8080".parse().unwrap()).with_password(Password::new("pw").unwrap());
        assert_eq!(g.link(), format!("http://127.0.0.1:8080/?key={}", "ab".repeat(32)));
        assert_eq!(g.check(&req("/api/tools", &[("host", "192.168.1.5:8080")])), Access::Refused("session"));
        assert_eq!(g.check(&req("/api/tools", &[("host", "192.168.1.5:9090")])), Access::Refused("host"));
        let cookie = format!("{}={}", g.name, g.cookie);
        let ok =
            req("/api/tools", &[("host", "pc.local:8080"), ("cookie", &cookie), ("origin", "http://pc.local:8080")]);
        assert_eq!(g.check(&ok), Access::Allowed);
        let foreign =
            req("/api/tools", &[("host", "pc.local:8080"), ("cookie", &cookie), ("origin", "http://evil:8080")]);
        assert_eq!(g.check(&foreign), Access::Refused("origin"));
        let p = g.password().unwrap();
        assert!(p.matches("pw") && !p.matches("pW") && !p.matches(""));
    }

    #[test]
    fn secrets_are_random_and_compared_whole() {
        let (a, b) = (new_secret().unwrap(), new_secret().unwrap());
        assert_eq!(a.len(), 64);
        assert_ne!(a, b);
        assert!(same("abc", "abc") && !same("abc", "abd") && !same("abc", "ab"));
    }

    #[test]
    fn the_headers_of_every_response() {
        let r = secure(Response::text(200, "x"));
        let names: Vec<&str> = r.headers.iter().map(|(k, _)| k.as_str()).collect();
        for h in ["Content-Security-Policy", "X-Content-Type-Options", "Referrer-Policy", "Cache-Control"] {
            assert!(names.contains(&h), "{h}");
        }
        assert!(!names.iter().any(|n| n.starts_with("Access-Control")));
        assert!(r.headers.iter().any(|(k, v)| k == "Referrer-Policy" && v == "same-origin"));
    }
}
