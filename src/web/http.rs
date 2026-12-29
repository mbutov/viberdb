//! A small HTTP/1.1 for the web interface (spec 022 research R2): one request per connection, parsed with
//! limits; a response with a length, or a stream in chunks.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};

/// The request line and the headers together, at most.
pub const MAX_HEAD: usize = 16 * 1024;
/// A body, at most.
pub const MAX_BODY: usize = 64 * 1024;

/// A parsed request.
#[derive(Debug, Default)]
pub struct Request {
    pub method: String,
    /// the path without the query, percent-decoded
    pub path: String,
    pub query: HashMap<String, String>,
    /// header names in lower case
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
    /// the address of the client
    pub peer: Option<std::net::IpAddr>,
    /// the connection, for `gone`
    pub client: Option<std::net::TcpStream>,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }

    /// The value of a cookie.
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.header("cookie")?.split(';').find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('='))
    }

    /// Whether the client closed the connection while its answer is being prepared.
    pub fn gone(&self) -> bool {
        let Some(s) = &self.client else { return false };
        if s.set_nonblocking(true).is_err() {
            return true;
        }
        let read = s.peek(&mut [0]);
        let _ = s.set_nonblocking(false);
        match read {
            Ok(n) => n == 0,
            Err(e) => !matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted),
        }
    }
}

/// Why a request was not read: the status to answer with, or nothing for a connection that went away.
#[derive(Debug, PartialEq, Eq)]
pub enum Bad {
    Status(u16),
    Gone,
}

impl From<io::Error> for Bad {
    fn from(_: io::Error) -> Bad {
        Bad::Gone
    }
}

/// Reads one request.
pub fn read(stream: impl Read) -> Result<Request, Bad> {
    let mut r = BufReader::new(stream.take((MAX_HEAD + MAX_BODY) as u64));
    let mut head = 0;
    let mut line = String::new();
    let mut next = |r: &mut BufReader<_>, line: &mut String| -> Result<(), Bad> {
        line.clear();
        let n = r.read_line(line)?;
        head += n;
        if n == 0 {
            return Err(Bad::Gone);
        }
        if head > MAX_HEAD {
            return Err(Bad::Status(431));
        }
        Ok(())
    };
    next(&mut r, &mut line)?;
    let mut parts = line.trim_end().split(' ');
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next()) else {
        return Err(Bad::Status(400));
    };
    if !version.starts_with("HTTP/1.") || parts.next().is_some() {
        return Err(Bad::Status(400));
    }
    let mut req = Request { method: method.to_string(), ..Request::default() };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    req.path = decode(path).ok_or(Bad::Status(400))?;
    req.query = form(query.as_bytes()).into_iter().collect();
    loop {
        next(&mut r, &mut line)?;
        let l = line.trim_end_matches(['\r', '\n']);
        if l.is_empty() {
            break;
        }
        let (k, v) = l.split_once(':').ok_or(Bad::Status(400))?;
        req.headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
    }
    if req.headers.contains_key("transfer-encoding") {
        return Err(Bad::Status(411));
    }
    let len: usize = match req.header("content-length") {
        Some(v) => v.parse().map_err(|_| Bad::Status(400))?,
        None => 0,
    };
    if len > MAX_BODY {
        return Err(Bad::Status(413));
    }
    req.body = vec![0; len];
    r.read_exact(&mut req.body)?;
    Ok(req)
}

/// `%XX` and `+` decoded; None for a broken escape (not two hex digits) or bytes that are not UTF-8.
pub fn decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let hex = s.get(i + 1..i + 3).filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// The pairs of `application/x-www-form-urlencoded` data (a query, a form body), in order: `a=1&b=2&a=3` gives
/// three, a name may repeat; a name without `=` has an empty value, a pair with a broken escape is left out, and
/// bytes that are not UTF-8 become U+FFFD.
pub fn form(data: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(data)
        .split('&')
        .filter(|p| !p.is_empty())
        .filter_map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            Some((decode(k)?, decode(v)?))
        })
        .collect()
}

/// A response: its status, headers and body.
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Body,
}

/// A function that writes a body as it goes.
pub type Writer = Box<dyn FnOnce(&mut dyn Write) -> io::Result<()> + Send>;

/// A body known in full, or written in chunks by a function.
pub enum Body {
    Bytes(Vec<u8>),
    Stream(Writer),
    /// so many bytes written by a function
    Sized(u64, Writer),
}

impl Response {
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Response {
        Response { status, headers: vec![("Content-Type".into(), content_type.into())], body: Body::Bytes(body.into()) }
    }

    pub fn text(status: u16, text: &str) -> Response {
        Response::new(status, "text/plain; charset=utf-8", text)
    }

    /// `204`: the browser stays on the page it shows.
    pub fn nothing() -> Response {
        Response { status: 204, headers: Vec::new(), body: Body::Bytes(Vec::new()) }
    }

    pub fn json(status: u16, v: &serde_json::Value) -> Response {
        Response::new(status, "application/json", v.to_string())
    }

    pub fn stream(content_type: &str, f: impl FnOnce(&mut dyn Write) -> io::Result<()> + Send + 'static) -> Response {
        Response {
            status: 200,
            headers: vec![("Content-Type".into(), content_type.into())],
            body: Body::Stream(Box::new(f)),
        }
    }

    pub fn with(mut self, name: &str, value: &str) -> Response {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Writes the response; `head_only` for `HEAD` (the headers of the body, not the body).
    pub fn write(self, out: &mut impl Write, head_only: bool) -> io::Result<()> {
        let mut head = format!("HTTP/1.1 {} {}\r\nConnection: close\r\n", self.status, reason(self.status));
        for (k, v) in &self.headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        match self.body {
            Body::Bytes(b) => {
                // a 204 has no body, so no length either (RFC 9110 8.6)
                if self.status != 204 {
                    head.push_str(&format!("Content-Length: {}\r\n", b.len()));
                }
                head.push_str("\r\n");
                out.write_all(head.as_bytes())?;
                if !head_only {
                    out.write_all(&b)?;
                }
            }
            Body::Sized(n, f) => {
                head.push_str(&format!("Content-Length: {n}\r\n\r\n"));
                out.write_all(head.as_bytes())?;
                if !head_only {
                    f(out)?;
                }
            }
            Body::Stream(f) => {
                head.push_str("Transfer-Encoding: chunked\r\n\r\n");
                out.write_all(head.as_bytes())?;
                if !head_only {
                    let mut chunks = Chunks(out);
                    f(&mut chunks)?;
                    chunks.0.write_all(b"0\r\n\r\n")?;
                }
            }
        }
        out.flush()
    }
}

/// Writes what it gets as chunks of the chunked transfer coding.
struct Chunks<'a, W: Write>(&'a mut W);

impl<W: Write> Write for Chunks<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if !buf.is_empty() {
            write!(self.0, "{:x}\r\n", buf.len())?;
            self.0.write_all(buf)?;
            self.0.write_all(b"\r\n")?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        206 => "Partial Content",
        303 => "See Other",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Request, Bad> {
        read(s.as_bytes())
    }

    #[test]
    fn a_request_with_a_query_headers_and_a_body() {
        let r = parse("POST /api/call/chats?x=a%20b&y=1+2 HTTP/1.1\r\nHost: 127.0.0.1:5\r\nCookie: a=1; vdb=ff\r\nContent-Length: 2\r\n\r\n{}")
            .unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str()), ("POST", "/api/call/chats"));
        assert_eq!((r.query["x"].as_str(), r.query["y"].as_str()), ("a b", "1 2"));
        assert_eq!((r.header("host"), r.cookie("vdb"), r.cookie("v")), (Some("127.0.0.1:5"), Some("ff"), None));
        assert_eq!(r.body, b"{}");
    }

    #[test]
    fn a_client_that_closed_the_connection_is_gone() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let client = std::net::TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let req = Request { client: Some(listener.accept().unwrap().0), ..Request::default() };
        assert!(!req.gone(), "it waits for its answer");
        drop(client);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !req.gone() {
            assert!(std::time::Instant::now() < end);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(!Request::default().gone());
    }

    #[test]
    fn form_data_in_order_with_repeated_names() {
        let pairs = |s: &str| form(s.as_bytes());
        let p = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(pairs("chat=1&since=&chat=2&&x"), [p("chat", "1"), p("since", ""), p("chat", "2"), p("x", "")]);
        assert_eq!(pairs("a+b=c+d%2B%20e&%D0%AF=%d1%8f"), [p("a b", "c d+ e"), p("Я", "я")]);
        assert_eq!(pairs("a=1=2"), [p("a", "1=2")], "the first = splits");
        for broken in ["a=%zz", "a=%4", "a=%", "a=%+1", "%g0=1", "a=%ff"] {
            assert_eq!(pairs(&format!("{broken}&b=2")), [p("b", "2")], "{broken} is left out");
        }
        assert_eq!(form(b"a=\xff"), [p("a", "\u{fffd}")]);
        assert_eq!(pairs(""), []);
    }

    #[test]
    fn what_is_refused() {
        assert_eq!(parse("GET /\r\n\r\n").unwrap_err(), Bad::Status(400));
        assert_eq!(parse("GET / SPDY/3\r\n\r\n").unwrap_err(), Bad::Status(400));
        assert_eq!(parse("GET /%zz HTTP/1.1\r\n\r\n").unwrap_err(), Bad::Status(400));
        assert_eq!(parse("GET / HTTP/1.1\r\nno colon\r\n\r\n").unwrap_err(), Bad::Status(400));
        let big = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD));
        assert_eq!(parse(&big).unwrap_err(), Bad::Status(431));
        let body = format!("POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n", MAX_BODY + 1);
        assert_eq!(parse(&body).unwrap_err(), Bad::Status(413));
        assert_eq!(parse("POST / HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap_err(), Bad::Status(411));
        assert_eq!(parse("GET / HTTP/1.1\r\nHost: a\r\n").unwrap_err(), Bad::Gone, "the head never ended");
        assert_eq!(parse("POST / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab").unwrap_err(), Bad::Gone);
    }

    #[test]
    fn responses_with_a_length_and_in_chunks() {
        let mut out = Vec::new();
        Response::text(200, "hi").with("X-A", "1").write(&mut out, false).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.starts_with("HTTP/1.1 200 OK\r\n"), "{s}");
        assert!(s.contains("X-A: 1\r\n") && s.ends_with("Content-Length: 2\r\n\r\nhi"), "{s}");
        let mut out = Vec::new();
        Response::stream("application/zip", |w| w.write_all(b"abc").and_then(|()| w.write_all(b"de")))
            .write(&mut out, false)
            .unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.ends_with("Transfer-Encoding: chunked\r\n\r\n3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n"), "{s}");
        let mut out = Vec::new();
        Response::nothing().write(&mut out, false).unwrap();
        assert_eq!(out, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
        let mut out = Vec::new();
        Response::text(404, "none").write(&mut out, true).unwrap();
        assert!(String::from_utf8(out).unwrap().ends_with("Content-Length: 4\r\n\r\n"));
    }
}
