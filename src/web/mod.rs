//! `viberdb web` (spec 022): a web interface to the history, served on this machine to the owner's browser.
//! An entry beside `cli` and `mcp`: `http` reads requests and writes responses, `guard` decides who gets in,
//! `routes` answers, `api` runs the MCP tools for the pages.

mod api;
mod guard;
mod http;
mod routes;

use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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

/// The clap arguments of `viberdb web` (contracts/cli.md); the global options set the source.
#[derive(clap::Args, Debug)]
pub struct Params {
    /// the port to listen on (default: one the system gives)
    #[arg(long)]
    pub port: Option<u16>,
    /// do not open the browser
    #[arg(long)]
    pub no_open: bool,
}

/// What the connections share.
pub struct Server {
    guard: Guard,
    api: Api,
}

/// Serves the history of `source` until an interruption; `ready` gets the link once the port is bound.
pub fn serve(source: SourceSpec, params: &Params, ready: impl FnOnce(&str)) -> Result<()> {
    let mut source = source;
    let refresh = AtomicBool::new(std::mem::take(&mut source.refresh));
    let api = Api { source, refresh };
    if let Some(e) = api.check() {
        return fail(e);
    }
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, params.port.unwrap_or(0)));
    let listener = match TcpListener::bind(addr) {
        Ok(l) => l,
        Err(e) => return fail(format!("cannot listen on {addr}: {e}")),
    };
    let addr = listener.local_addr()?;
    let server = Arc::new(Server { guard: Guard::new(guard::new_secret()?, addr), api });
    interrupt::gentle_stop();
    ready(&server.guard.link());
    accept(&listener, &server)
}

/// The loop of connections until an interruption asks to stop; a thread per connection.
fn accept(listener: &TcpListener, server: &Arc<Server>) -> Result<()> {
    listener.set_nonblocking(true)?;
    let busy = Arc::new(AtomicUsize::new(0));
    while !interrupt::stop_asked() {
        match listener.accept() {
            Ok((stream, _)) => {
                if busy.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                    let _ = answer_busy(stream);
                    continue;
                }
                busy.fetch_add(1, Ordering::SeqCst);
                let (server, busy) = (Arc::clone(server), Arc::clone(&busy));
                thread::spawn(move || {
                    let _ = handle(&server, stream);
                    busy.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(100)),
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn answer_busy(mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    guard::secure(Response::text(503, "busy: too many connections")).write(&mut stream, false)
}

/// One request and its answer.
fn handle(server: &Server, mut stream: TcpStream) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let response = match http::read(&stream) {
        Ok(req) => {
            let head = req.method == "HEAD";
            return guard::secure(routes::route(server, &req)).write(&mut stream, head);
        }
        Err(Bad::Gone) => return Ok(()),
        Err(Bad::Status(s)) => Response::text(s, "bad request"),
    };
    guard::secure(response).write(&mut stream, false)
}
