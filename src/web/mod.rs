//! `viberdb web` (spec 022): a web interface to the history, served on this machine to the owner's browser.
//! An entry beside `cli` and `mcp`: `http` reads requests and writes responses, `guard` decides who gets in,
//! `routes` answers, `api` runs the MCP tools for the pages.

mod about;
mod api;
mod code;
mod contacts;
mod export;
mod files;
mod guard;
mod http;
mod instance;
mod kept;
mod progress;
mod routes;
mod service;
mod tray;
mod zip;

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

use crate::base::error::{Result, fail};
use crate::base::interrupt;
use crate::cmd::SourceSpec;
use api::Api;
use guard::Guard;
use http::{Bad, Response};

/// Connections served at once, at most (contracts/http.md).
const MAX_CONNECTIONS: usize = 32;
/// The time a client has to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest wait for a client to take a part of an answer.
const WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// A request read within one time for all of it, not per read: a client sending a byte now and then does not
/// keep a thread.
struct Deadline<'a> {
    stream: &'a TcpStream,
    end: std::time::Instant,
}

impl<'a> Deadline<'a> {
    fn new(stream: &'a TcpStream, within: Duration) -> Self {
        Deadline { stream, end: std::time::Instant::now() + within }
    }
}

impl std::io::Read for Deadline<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let left = self.end.saturating_duration_since(std::time::Instant::now());
        if left.is_zero() {
            return Err(std::io::Error::new(ErrorKind::TimedOut, "the request took too long"));
        }
        self.stream.set_read_timeout(Some(left))?;
        std::io::Read::read(&mut self.stream, buf)
    }
}

/// The clap arguments of `viberdb web` (contracts/cli.md); the global options set the source.
#[derive(clap::Args, Debug)]
pub struct Params {
    /// the port to listen on (default: one the system gives)
    #[arg(long)]
    pub port: Option<u16>,
    /// listen on this address instead of this computer only, e.g. 0.0.0.0:8080 (other devices of the network
    /// then reach the history: a password is needed, from VIBERDB_WEB_PASSWORD or --password-file)
    #[arg(long, value_name = "ADDRESS:PORT", conflicts_with = "port")]
    pub listen: Option<String>,
    /// the file whose first line is the password of --listen (not the password itself: other users see arguments)
    #[arg(long, value_name = "FILE", requires = "listen")]
    pub password_file: Option<std::path::PathBuf>,
    /// do not open the browser
    #[arg(long)]
    pub no_open: bool,
    /// stop after MINUTES without requests (an open page keeps asking; the shortcut of `install` uses it);
    /// on Windows the console window goes away
    #[arg(long, value_name = "MINUTES")]
    pub idle: Option<u64>,
    /// print the link of the web interface the backup service serves (`[backup] web`) and exit
    #[arg(long, conflicts_with_all = ["port", "new_secret"])]
    pub link: bool,
    /// replace the secret of the service's web interface (the old link and its sessions end), print the new link
    #[arg(long, conflicts_with = "port")]
    pub new_secret: bool,
}

pub use service::{service_link, start_service, upgraded};
pub use tray::stop_tray;

/// What the connections share.
pub struct Server {
    guard: RwLock<Guard>,
    addr: SocketAddr,
    /// the server of the backup service: its secret is the kept one, read again when it changed
    kept: bool,
    api: Api,
    /// an upgrade replaced the binary: stop and start it in place of this process
    restart: AtomicBool,
    /// when the last request came or ended (seconds since the start of the server), for `--idle`
    last: AtomicU64,
    started: std::time::Instant,
    /// the wait after wrong passwords of the network mode (research R11)
    throttle: std::sync::Mutex<guard::Throttle>,
    /// how far the exports are, for the pages that asked for them
    exports: progress::Exports,
}

/// The variable that holds the password of the network mode.
const PASSWORD_VAR: &str = "VIBERDB_WEB_PASSWORD";

/// The address `params` listen on.
fn address(params: &Params) -> Result<SocketAddr> {
    match &params.listen {
        Some(a) => a.parse().or_else(|_| fail(format!("--listen needs ADDRESS:PORT, such as 0.0.0.0:8080, not {a}"))),
        None => Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, params.port.unwrap_or(0)))),
    }
}

/// Whether `params` open the history to the network (an address other than this computer's loopback).
pub fn is_network(params: &Params) -> bool {
    address(params).is_ok_and(|a| !a.ip().is_loopback())
}

/// The password of the network mode: the variable, else the first line of --password-file.
fn password(params: &Params) -> Result<Option<guard::Password>> {
    let text = match (std::env::var(PASSWORD_VAR), &params.password_file) {
        (Ok(p), _) if !p.is_empty() => p,
        (_, Some(f)) => match std::fs::read_to_string(f) {
            Ok(t) => t.lines().next().unwrap_or_default().to_string(),
            Err(e) => return fail(format!("{}: {e}", f.display())),
        },
        _ => return Ok(None),
    };
    if text.is_empty() {
        return fail("the password is empty");
    }
    guard::Password::new(&text).map(Some)
}

/// The secret a restarted server gets from the one that started it (FR-022): the sessions stay.
const SECRET_VAR: &str = "VIBERDB_WEB_SECRET";

impl Server {
    fn new(api: Api, addr: SocketAddr, secret: String, kept: bool) -> Server {
        let guard = Guard::new(secret, addr);
        Server {
            guard: RwLock::new(if kept { guard.lasting() } else { guard }),
            addr,
            kept,
            api,
            restart: AtomicBool::new(false),
            last: AtomicU64::new(0),
            started: std::time::Instant::now(),
            throttle: std::sync::Mutex::default(),
            exports: progress::Exports::default(),
        }
    }

    /// The access of a request; the server of the service reads its secret again when a request does not match
    /// (`viberdb web --new-secret` replaced it).
    fn check(&self, req: &http::Request) -> guard::Access {
        let access = self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).check(req);
        if !matches!(access, guard::Access::Refused(_)) || !self.kept {
            return access;
        }
        self.reread_secret();
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).check(req)
    }

    /// The server of the service takes the kept secret when it was replaced.
    fn reread_secret(&self) {
        let Some(secret) = kept::read() else { return };
        let mut g = self.guard.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        if !g.has_secret(&secret) {
            *g = Guard::new(secret, self.addr).lasting();
        }
    }

    /// The answers to other viberdb processes of this computer (`Guard::local`): the proof, a one-time code.
    fn local(&self, req: &http::Request) -> Option<http::Response> {
        if !matches!(req.path.as_str(), "/proof" | "/code") {
            return None;
        }
        if self.kept {
            self.reread_secret();
        }
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).local(req)
    }

    /// A link that opens one session, for the browser.
    pub fn code_link(&self) -> Result<String> {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).code_link()
    }

    /// The answer that gives a session.
    fn session(&self) -> Response {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).session()
    }

    /// The page for a browser that has the session, which lasts from now again (`Guard::renewed`).
    fn renewed(&self, page: Response) -> Response {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).renewed(page)
    }

    fn link(&self) -> String {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).link()
    }

    /// Whether other devices read the history here, with the password (`--listen`).
    fn is_network(&self) -> bool {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).password().is_some()
    }

    /// Whether the browser keeps the session when it is closed (the server of the service).
    fn is_lasting(&self) -> bool {
        self.guard.read().unwrap_or_else(std::sync::PoisonError::into_inner).is_lasting()
    }

    /// The context the commands of a request run in.
    fn ctx(&self) -> crate::cmd::Ctx {
        crate::cmd::Ctx { source: self.api.source.clone(), cancel: None }
    }
}

/// How the history is reached: a new server, or the one already serving the same source (FR-024).
pub enum Started {
    New,
    Running,
}

/// Serves the history of `source` until an interruption; `ready` gets the link once the port is bound, and unless
/// `--no-open` a one-time link for the browser (None when the server gave none). When a server of this version
/// already serves the same source, `ready` gets its links and nothing else starts.
/// `default_source`: no option chose the source, so the server of the backup service, when it runs, is the one.
pub fn serve(
    source: SourceSpec,
    params: &Params,
    default_source: bool,
    ready: impl FnOnce(&str, Started, Option<&str>),
) -> Result<()> {
    // the pages show every phone, also of people outside the address book (the owner's choice, 2026-12-28)
    let source = SourceSpec { phones: true, ..source };
    let restarted = std::env::var(SECRET_VAR).is_ok();
    // `--listen` asks for a server on that address: one already running elsewhere is not it
    let reuse = !restarted && params.listen.is_none();
    let service = (reuse && default_source && params.port.is_none()).then(service::running).flatten();
    if reuse && let Some(running) = service.or_else(|| instance::running(&source, params.port)) {
        let open = (!params.no_open).then(|| running.code_link()).flatten();
        ready(&running.link(), Started::Running, open.as_deref());
        return Ok(());
    }
    let record_source = source.clone();
    let mut source = source;
    let refresh = AtomicBool::new(std::mem::take(&mut source.refresh));
    let api = Api { source, refresh };
    if let Some(e) = api.check() {
        return fail(e);
    }
    let addr = address(params)?;
    let password = password(params)?;
    if !addr.ip().is_loopback() && password.is_none() {
        return fail(format!("a password is needed to listen on the network: set {PASSWORD_VAR} or --password-file"));
    }
    let listener = bind(addr)?;
    let addr = listener.local_addr()?;
    export::sweep();
    let secret = match std::env::var(SECRET_VAR) {
        Ok(s) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) => s,
        _ => guard::new_secret()?,
    };
    let mut server = Server::new(api, addr, secret.clone(), false);
    if let Some(p) = password {
        let g = server.guard.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
        server.guard = RwLock::new(g.with_password(p));
    }
    let server = Arc::new(server);
    let record = instance::record(&record_source, addr.port(), &secret);
    interrupt::gentle_stop();
    let open = (!params.no_open).then(|| server.code_link().ok()).flatten();
    ready(&server.link(), Started::New, open.as_deref());
    if params.idle.is_some() {
        crate::base::platform::detach_console();
    }
    accept(&listener, &server, params.idle.map(|m| m * 60))?;
    if server.restart.load(Ordering::SeqCst) {
        drop(listener);
        let r = restart(addr.port(), &secret);
        drop(record);
        return r;
    }
    drop(record);
    Ok(())
}

/// Binds the address; a port given that is still held (a restart) is tried again for a few seconds.
fn bind(addr: SocketAddr) -> Result<TcpListener> {
    let mut tries = 0;
    loop {
        match TcpListener::bind(addr) {
            Ok(l) => return Ok(l),
            Err(e) if e.kind() == ErrorKind::AddrInUse && addr.port() != 0 && tries < 30 => {
                tries += 1;
                thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return fail(format!("cannot listen on {addr}: {e}")),
        }
    }
}

/// Starts the upgraded binary with the arguments of this run, on the same port, with the same secret and
/// without opening the browser again, and waits for it: the terminal keeps one server, Ctrl+C stops it.
fn restart(port: u16, secret: &str) -> Result<()> {
    let exe = crate::setup::current_exe()?;
    let args = restart_args(std::env::args_os().skip(1).collect(), port);
    let status = std::process::Command::new(exe).args(args).env(SECRET_VAR, secret).status()?;
    match status.code() {
        Some(0) | None => Ok(()),
        Some(c) => fail(format!("the upgraded viberdb web ended with {c}")),
    }
}

/// The arguments of the restart: those of this run, the port (unless `--port` or `--listen` names it: `--listen`
/// conflicts with `--port`) and `--no-open`.
fn restart_args(mut args: Vec<std::ffi::OsString>, port: u16) -> Vec<std::ffi::OsString> {
    let named = |args: &[std::ffi::OsString], o: &str| {
        args.iter().any(|a| a == o || a.to_string_lossy().starts_with(&format!("{o}=")))
    };
    if !named(&args, "--port") && !named(&args, "--listen") {
        args.extend(["--port".into(), port.to_string().into()]);
    }
    if !named(&args, "--no-open") {
        args.push("--no-open".into());
    }
    args
}

/// The loop of connections until an interruption asks to stop; a thread per connection.
/// `idle`: seconds without requests (none in flight) after which the loop ends.
fn accept(listener: &TcpListener, server: &Arc<Server>, idle: Option<u64>) -> Result<()> {
    listener.set_nonblocking(true)?;
    let busy = Arc::new(AtomicUsize::new(0));
    while !interrupt::stop_asked() && !server.restart.load(Ordering::SeqCst) {
        if let Some(idle) = idle
            && busy.load(Ordering::SeqCst) == 0
            && server.started.elapsed().as_secs().saturating_sub(server.last.load(Ordering::SeqCst)) >= idle
        {
            break;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if busy.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                    let _ = answer_busy(stream);
                    continue;
                }
                busy.fetch_add(1, Ordering::SeqCst);
                let (server, busy) = (Arc::clone(server), Arc::clone(&busy));
                server.last.store(server.started.elapsed().as_secs(), Ordering::SeqCst);
                thread::spawn(move || {
                    // counted down also when the handler panics, or the slot would stay taken
                    let _done = Done(&server, &busy);
                    let _ = handle(&server, stream);
                });
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            // no descriptor left, or a client that went before it was taken: the server goes on
            Err(_) => thread::sleep(Duration::from_secs(1)),
        }
    }
    Ok(())
}

/// The end of a connection: the time of the last request, one connection less.
struct Done<'a>(&'a Server, &'a AtomicUsize);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.last.store(self.0.started.elapsed().as_secs(), Ordering::SeqCst);
        self.1.fetch_sub(1, Ordering::SeqCst);
    }
}

fn answer_busy(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    // the request is read first (what came in a moment): closing a socket with unread data resets the
    // connection, and the browser would show the reset instead of the answer
    stream.set_read_timeout(Some(Duration::from_millis(100)))?;
    let mut request = [0u8; 16 * 1024];
    let _ = std::io::Read::read(&mut stream, &mut request);
    guard::secure(Response::text(503, "busy: too many connections")).write(&mut stream, false)?;
    stream.shutdown(std::net::Shutdown::Write)
}

/// One request and its answer.
fn handle(server: &Server, mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    // a client that stops reading an answer (a file, an export) lets the thread go
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let response = match http::read(Deadline::new(&stream, READ_TIMEOUT)) {
        Ok(mut req) => {
            req.peer = stream.peer_addr().ok().map(|a| a.ip());
            req.client = stream.try_clone().ok();
            let head = req.method == "HEAD";
            return guard::secure(routes::route(server, &req)).write(&mut stream, head);
        }
        Err(Bad::Gone) => return Ok(()),
        Err(Bad::Status(s)) => Response::text(s, "bad request"),
    };
    guard::secure(response).write(&mut stream, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_restart_keeps_the_address_and_does_not_open_the_browser() {
        let args = |list: &[&str]| list.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        let shown = |a: Vec<std::ffi::OsString>| a.iter().map(|s| s.to_string_lossy().to_string()).collect::<Vec<_>>();
        assert_eq!(shown(restart_args(args(&["web"]), 4000)), ["web", "--port", "4000", "--no-open"]);
        assert_eq!(shown(restart_args(args(&["web", "--port", "9"]), 4000)), ["web", "--port", "9", "--no-open"]);
        assert_eq!(
            shown(restart_args(args(&["web", "--listen", "0.0.0.0:8080", "--no-open"]), 8080)),
            ["web", "--listen", "0.0.0.0:8080", "--no-open"],
            "--listen conflicts with --port"
        );
        assert_eq!(
            shown(restart_args(args(&["web", "--listen=0.0.0.0:8080"]), 8080)),
            ["web", "--listen=0.0.0.0:8080", "--no-open"]
        );
    }

    #[test]
    fn a_slow_client_has_one_time_for_the_whole_request() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let writer = thread::spawn(move || {
            let mut s = TcpStream::connect(addr).unwrap();
            // a byte every 50 ms: each read gets one well within any per-read timeout
            for b in b"GET / HTTP/1.1\r\nHost: x\r\n" {
                if std::io::Write::write_all(&mut s, &[*b]).is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        let (stream, _) = listener.accept().unwrap();
        let start = std::time::Instant::now();
        let r = http::read(Deadline::new(&stream, Duration::from_millis(300)));
        assert!(r.is_err(), "the request is refused");
        assert!(start.elapsed() < Duration::from_millis(900), "{:?}", start.elapsed());
        drop(stream);
        let _ = writer.join();
    }
}
