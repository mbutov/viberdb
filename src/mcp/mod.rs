//! `viberdb mcp`: the reading commands as tools of a Model Context Protocol server on stdin and stdout (spec
//! 011). An entry of the program beside `cli`: stdout carries only the messages of the protocol, a call is the
//! same `Command::run` the command line makes, with a sink that collects a page of records.
//!
//! The main thread reads stdin and answers everything but `tools/call`; each call runs in a thread of its own
//! and can be cancelled; the end of stdin cancels the calls, waits for them and ends the server. A request
//! with the version 2026-07-28 in its `_meta` is served without a handshake; `initialize` of the earlier
//! revisions makes them serve the requests without it for the rest of the process.

mod protocol;
pub mod sink;
pub mod tools;
mod web;

use std::collections::HashMap;
use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use serde_json::{Map, Value, json};

use crate::base::error::Result;
use crate::cmd::{At, Ctx, SourceSpec, Status};
use protocol::{Era, Request, complete, error, response, tool_error};
use sink::Page;

/// The clap arguments of `viberdb mcp`: none of its own, the global options set the source.
#[derive(clap::Args)]
pub struct Params {}

/// Where the answers go: one whole line at a time.
type Out = Arc<Mutex<Box<dyn Write + Send>>>;

/// What the calls share.
struct Server {
    source: SourceSpec,
    /// `--refresh` at the start: the first call that opens a history rebuilds the cache, once
    refresh: AtomicBool,
    out: Out,
    /// the cancel flags of the calls in flight, by the JSON of their id
    calls: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// `initialize` agreed on a revision of the earlier era: requests without a version are served by it
    legacy: AtomicBool,
}

/// Serves until stdin ends.
pub fn serve(source: SourceSpec) -> Result<()> {
    if io::stdin().is_terminal() {
        let _ = writeln!(io::stderr(), "viberdb mcp: an MCP server; it waits for a client on stdin (Ctrl+D ends it)");
    }
    let out: Out = Arc::new(Mutex::new(Box::new(io::stdout())));
    run(source, io::stdin().lock(), out)
}

/// The loop over the lines of `input`.
fn run(mut source: SourceSpec, input: impl BufRead, out: Out) -> Result<()> {
    let refresh = AtomicBool::new(std::mem::take(&mut source.refresh));
    let server =
        Arc::new(Server { source, refresh, out, calls: Mutex::new(HashMap::new()), legacy: AtomicBool::new(false) });
    let mut threads: Vec<JoinHandle<()>> = Vec::new();
    // a line that is not UTF-8 is a message that cannot be read, not the end of the session
    for line in input.split(b'\n') {
        let line = String::from_utf8_lossy(&line?).into_owned();
        if line.trim().is_empty() {
            continue;
        }
        match protocol::parse(&line) {
            Ok(r) => {
                if let Some(t) = server.handle(r) {
                    threads.push(t);
                }
            }
            Err(e) => server.send(&e),
        }
        threads.retain(|t| !t.is_finished());
    }
    for flag in lock(&server.calls).values() {
        flag.store(true, Ordering::Relaxed);
    }
    for t in threads {
        let _ = t.join();
    }
    Ok(())
}

/// A lock that a panicked thread did not leave unusable.
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Server {
    fn send(&self, msg: &Value) {
        let mut out = lock(&self.out);
        let _ = writeln!(out, "{msg}");
        let _ = out.flush();
    }

    /// Answers a message; a call gets a thread of its own, returned to be waited for at the end.
    fn handle(self: &Arc<Self>, r: Request) -> Option<JoinHandle<()>> {
        let Some(id) = r.id.clone() else {
            self.notification(&r);
            return None;
        };
        if r.method == "initialize" {
            let (_, result) = protocol::initialize(&r);
            self.legacy.store(true, Ordering::Relaxed);
            self.send(&response(&id, &result));
            return None;
        }
        let era = match protocol::era_of(&r, self.legacy.load(Ordering::Relaxed)) {
            Ok(era) => era,
            Err(e) => {
                self.send(&e);
                return None;
            }
        };
        let result = match r.method.as_str() {
            "server/discover" => protocol::discover(),
            "tools/list" => protocol::tools_list(&[tools::list(), vec![web::tool()]].concat()),
            // gone with 2026-07-28
            "ping" if era == Era::Legacy => json!({}),
            "tools/call" => return Some(self.start_call(id, r.params, era)),
            m => {
                self.send(&error(&id, protocol::METHOD_NOT_FOUND, &format!("no method {m}"), None));
                return None;
            }
        };
        self.send(&response(&id, &era.shape(result)));
        None
    }

    /// `notifications/cancelled` stops a call; other notifications need nothing.
    fn notification(&self, r: &Request) {
        if r.method == "notifications/cancelled"
            && let Some(id) = r.params.get("requestId")
            && let Some(flag) = lock(&self.calls).get(&id.to_string())
        {
            flag.store(true, Ordering::Relaxed);
        }
    }

    fn start_call(self: &Arc<Self>, id: Value, params: Map<String, Value>, era: Era) -> JoinHandle<()> {
        let cancel = Arc::new(AtomicBool::new(false));
        lock(&self.calls).insert(id.to_string(), cancel.clone());
        let server = Arc::clone(self);
        thread::spawn(move || {
            let result = server.call(&params, &cancel);
            lock(&server.calls).remove(&id.to_string());
            // a cancelled call gets no answer (the client no longer waits for it)
            if !cancel.load(Ordering::Relaxed) {
                server.send(&response(&id, &era.shape(result)));
            }
        })
    }

    /// The result of `tools/call`.
    fn call(&self, params: &Map<String, Value>, cancel: &Arc<AtomicBool>) -> Value {
        let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
        let args = match params.get("arguments") {
            Some(Value::Object(m)) => m.clone(),
            _ => Map::new(),
        };
        if name == web::NAME {
            return web::call(&self.source, &args);
        }
        match run_tool(&self.source, &self.refresh, name, &args, cancel) {
            Ran::Refused(e) => tool_error(&e),
            Ran::Error(e) => protocol::command_error(&e),
            Ran::Done { page, call, failed } => result(name, &page, &call, failed),
        }
    }
}

/// What a call of a tool gave.
pub enum Ran {
    /// the tool or its arguments were refused (the text the command line would show)
    Refused(String),
    /// the command failed
    Error(String),
    /// the page of records; `failed` when the command ended with its failure status (records may be there)
    Done { page: Page, call: tools::Call, failed: bool },
}

/// Runs a tool on `source` as `tools/call` does (also for the web interface, spec 022 research R3): the same
/// parsing, sources and page; `refresh` is taken by the first call that reads a source.
pub fn run_tool(
    source: &SourceSpec,
    refresh: &AtomicBool,
    name: &str,
    args: &Map<String, Value>,
    cancel: &Arc<AtomicBool>,
) -> Ran {
    let (command, call) = match tools::parse(name, args) {
        Ok(c) => c,
        Err(e) => return Ran::Refused(e.to_string()),
    };
    let mut source = source.clone();
    if call.account.is_some() {
        source.account.clone_from(&call.account);
    }
    if command.accepts().source && refresh.swap(false, Ordering::Relaxed) {
        source.refresh = true;
    }
    let checked = command.check(matches!(source.at, At::Plain(_)), matches!(source.at, At::Backup(_)));
    let ctx = Ctx { source, cancel: Some(cancel.clone()) };
    let mut page = Page::new(call.offset, call.page, cancel.clone());
    match checked.and_then(|()| command.run(&ctx, &mut page)) {
        Ok(Status::Ok) => Ran::Done { page, call, failed: false },
        Ok(Status::Failed) => Ran::Done { page, call, failed: true },
        Err(e) if e.is_stop() => Ran::Done { page, call, failed: false },
        Err(e) => Ran::Error(e.to_string()),
    }
}

/// The continuation of a result (FR-004): the next offset, or for `events` the cursor to go on from.
pub fn next(name: &str, page: &Page, call: &tools::Call) -> Value {
    match (name, call.limit) {
        ("events", Some(limit)) if page.records.len() >= limit => json!({"after": page.cursor}),
        ("events", _) => Value::Null,
        _ if page.more => json!({"offset": call.offset + page.records.len()}),
        _ => Value::Null,
    }
}

/// The result of a call (research R5): the notice first, outside the records; the records structured and as
/// JSON Lines; the notes of the command.
fn result(name: &str, page: &Page, call: &tools::Call, failed: bool) -> Value {
    let mut s = Map::new();
    let mut content = Vec::new();
    if name == "docs" {
        // the documentation, not the history: no notice
        s.insert("text".into(), page.lines.join("\n").into());
        content.push(json!({"type": "text", "text": page.lines.join("\n")}));
    } else {
        content.push(json!({"type": "text", "text": protocol::NOTICE}));
        s.insert("notice".into(), protocol::NOTICE.into());
        let lines: Vec<String> = page.records.iter().map(Value::to_string).collect();
        content.push(json!({"type": "text", "text": lines.join("\n")}));
        s.insert("records".into(), Value::Array(page.records.clone()));
    }
    if !page.notes.is_empty() {
        content.push(json!({"type": "text", "text": page.notes.join("\n")}));
    }
    s.insert("notes".into(), page.notes.clone().into());
    if name == "events" {
        s.insert("cursor".into(), page.cursor.clone().map_or(Value::Null, Value::from));
    }
    s.insert("next".into(), next(name, page, call));
    complete(json!({"content": content, "structuredContent": s, "isError": failed}))
}
