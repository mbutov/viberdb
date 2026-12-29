//! How far the exports of the web interface are (`GET /api/export/<id>`, spec 022 research R8): the page makes a
//! random id, sends it with the form of the export and asks by it until the export ends.

use std::collections::VecDeque;
use std::io::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Value, json};

use super::http::Response;
use crate::cmd::export::Step;

/// Exports remembered, at most: as many as connections served at once, so a running one is not forgotten.
const MAX: usize = super::MAX_CONNECTIONS;

/// Where an export is.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    /// the history is being opened (the cache synced)
    Open,
    /// the messages of a chat, their files looked up, the pages written
    Messages(Step),
    /// the archive on its way: files written, of all
    Download(usize, usize),
    Done,
    /// the browser went away or cancelled the download
    Stopped,
    Failed(String),
}

impl Phase {
    fn ended(&self) -> bool {
        matches!(self, Phase::Done | Phase::Stopped | Phase::Failed(_))
    }

    fn json(&self) -> Value {
        match self {
            Phase::Open => json!({"phase": "open"}),
            Phase::Messages(s) => json!({"phase": if s.pages { "pages" } else { "messages" }, "chat": s.chat,
                                         "chats": s.chats, "done": s.done, "of": s.of, "files": s.files}),
            Phase::Download(done, of) => json!({"phase": "download", "done": done, "of": of}),
            Phase::Done => json!({"phase": "done"}),
            Phase::Stopped => json!({"phase": "stopped"}),
            Phase::Failed(e) => json!({"phase": "failed", "error": e}),
        }
    }
}

type Shared = Arc<Mutex<Phase>>;

/// A lock of a thread that panicked is taken as it is.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The exports pages may ask about, oldest first.
#[derive(Default)]
pub struct Exports(Mutex<VecDeque<(String, Shared)>>);

impl Exports {
    /// A new export, under the id of the page when it sent one (32 hex digits; None for anything else).
    pub fn start(&self, id: Option<&str>) -> Option<Job> {
        let phase: Shared = Arc::new(Mutex::new(Phase::Open));
        if let Some(id) = id {
            if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let mut all = lock(&self.0);
            all.retain(|(i, _)| i != id);
            if all.len() >= MAX {
                let ended = all.iter().position(|(_, p)| lock(p).ended()).unwrap_or(0);
                all.remove(ended);
            }
            all.push_back((id.to_string(), Arc::clone(&phase)));
        }
        Some(Job { phase, asked: id.is_some() })
    }

    /// `POST /api/export/<id>/stop`: the export ends at its next step; one that ended already stays as it is.
    pub fn stop(&self, id: &str) -> Response {
        let Some(phase) = lock(&self.0).iter().find(|(i, _)| i == id).map(|(_, p)| Arc::clone(p)) else {
            return Response::text(404, "not found");
        };
        let mut p = lock(&phase);
        if !p.ended() {
            *p = Phase::Stopped;
        }
        Response::json(200, &p.json())
    }

    /// `GET /api/export/<id>`.
    pub fn answer(&self, id: &str) -> Response {
        let found = lock(&self.0).iter().find(|(i, _)| i == id).map(|(_, p)| lock(p).json());
        found.map_or_else(|| Response::text(404, "not found"), |v| Response::json(200, &v))
    }
}

/// A running export; dropped before its end (the browser went away before the archive), it is stopped.
pub struct Job {
    phase: Shared,
    /// a page asks about it, so it shows the error itself
    asked: bool,
}

impl Job {
    /// The first end stays.
    fn set(&self, to: Phase) {
        let mut p = lock(&self.phase);
        if !p.ended() {
            *p = to;
        }
    }

    pub fn messages(&self, s: Step) {
        self.set(Phase::Messages(s));
    }

    pub fn download(&self, done: usize, of: usize) {
        self.set(Phase::Download(done, of));
    }

    /// The page cancelled it.
    pub fn cancelled(&self) -> bool {
        *lock(&self.phase) == Phase::Stopped
    }

    /// The writer of the archive: it fails once the export is cancelled, in the middle of a file too.
    pub fn writer<'a>(&'a self, w: &'a mut dyn Write) -> impl Write + 'a {
        Cancellable { job: self, w }
    }

    /// The browser went away while the export was being prepared.
    pub fn stopped(&self) {
        self.set(Phase::Stopped);
    }

    /// The end of the download: an error of the connection is the browser's, any other one the server's.
    pub fn end(&self, r: &io::Result<()>) {
        use io::ErrorKind::{BrokenPipe, ConnectionAborted, ConnectionReset, TimedOut, WouldBlock};
        self.set(match r {
            Ok(()) => Phase::Done,
            Err(e) if matches!(e.kind(), BrokenPipe | ConnectionAborted | ConnectionReset | TimedOut | WouldBlock) => {
                Phase::Stopped
            }
            Err(e) => Phase::Failed(e.to_string()),
        });
    }

    /// The answer to an export that was not made: to a page that asks by the id nothing, so the browser stays on
    /// it and it shows the error; to a plain form the error.
    pub fn failed(&self, status: u16, error: &str) -> Response {
        self.set(Phase::Failed(error.to_string()));
        if self.asked { Response::nothing() } else { Response::text(status, error) }
    }
}

struct Cancellable<'a> {
    job: &'a Job,
    w: &'a mut dyn Write,
}

impl Write for Cancellable<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.job.cancelled() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        self.w.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.set(Phase::Stopped);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phase(e: &Exports, id: &str) -> Option<String> {
        let all = lock(&e.0);
        let p = &all.iter().find(|(i, _)| i == id)?.1;
        let v = lock(p).json();
        v["phase"].as_str().map(str::to_string)
    }

    #[test]
    fn an_export_is_followed_by_its_id_to_its_end() {
        let e = Exports::default();
        for bad in ["", "1", &"g".repeat(32), &"a".repeat(33)] {
            assert!(e.start(Some(bad)).is_none(), "{bad}");
        }
        let id = "0123456789abcdef0123456789abcdef";
        assert_eq!(e.answer(id).status, 404);
        let job = e.start(Some(id)).unwrap();
        assert_eq!(phase(&e, id).as_deref(), Some("open"));
        job.messages(Step { chat: 1, chats: 1, done: 5, of: 9, pages: false, files: 2 });
        assert_eq!(phase(&e, id).as_deref(), Some("messages"));
        assert_eq!(job.failed(500, "no such chat").status, 204, "the page shows the error itself");
        drop(job);
        assert_eq!(phase(&e, id).as_deref(), Some("failed"), "the first end stays");
        drop(e.start(Some(id)));
        assert_eq!(phase(&e, id).as_deref(), Some("stopped"));
        let ends = [
            (Ok(()), "done"),
            (Err(io::ErrorKind::BrokenPipe.into()), "stopped"),
            (Err(io::Error::other("x")), "failed"),
        ];
        for (r, want) in ends {
            e.start(Some(id)).unwrap().end(&r);
            assert_eq!(phase(&e, id).as_deref(), Some(want));
        }
        assert_eq!(e.start(None).unwrap().failed(500, "x").status, 500, "a plain form gets the error");
    }

    #[test]
    fn a_bounded_number_is_remembered_the_running_ones_first() {
        let e = Exports::default();
        let id = |n: usize| format!("{n:032x}");
        let running = e.start(Some(&id(0))).unwrap();
        for n in 1..=MAX * 2 {
            drop(e.start(Some(&id(n))));
        }
        assert_eq!(lock(&e.0).len(), MAX);
        assert_eq!(phase(&e, &id(0)).as_deref(), Some("open"));
        assert_eq!(phase(&e, &id(1)), None, "the oldest ended one is forgotten");
        drop(running);
    }
}
