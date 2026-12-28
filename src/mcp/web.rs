//! The tool `web` (spec 022 FR-032): the history in the browser for the owner, from an agent without a
//! terminal (Claude Desktop). It runs `viberdb web --idle 10` for the source of the server as a process of its
//! own (the server of that source when one runs, else a new one that ends ten minutes after its page is
//! closed), reads the link from what it prints, and answers with it.

use std::fs;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::protocol::{complete, tool_error};
use crate::base::paths;
use crate::cmd::SourceSpec;

pub const NAME: &str = "web";

/// How long the first page may take: a new server opens the history first (a sync of the cache).
const WAIT: Duration = Duration::from_secs(120);

/// The tool of `tools/list`.
pub fn tool() -> Value {
    json!({
        "name": NAME,
        "title": "viberdb web",
        "description": "Open the history in the browser on this computer, for the owner to look through \
            themselves: starts the web interface of viberdb for the source of this server (or finds the one \
            running) and answers with its link. The link carries a secret that opens the history: give it \
            only to the owner, never put it into shared places.",
        "inputSchema": {
            "type": "object",
            "properties": {"open": {"type": "boolean", "description": "open the browser (default: true); false only gives the link"}},
            "required": [],
            "additionalProperties": false
        },
        "annotations": {"readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false},
    })
}

/// The result of a call.
pub fn call(source: &SourceSpec, args: &Map<String, Value>) -> Value {
    if let Some(k) = args.keys().find(|k| *k != "open") {
        return tool_error(&format!("web: unknown parameter {k}"));
    }
    let open = match args.get("open") {
        None => true,
        Some(Value::Bool(b)) => *b,
        Some(_) => return tool_error("web: open is true or false"),
    };
    match start(source, open) {
        Ok(link) => {
            let text = if open {
                format!("The history is open in the browser: {link}")
            } else {
                format!("The history is at {link}")
            };
            complete(json!({
                "content": [{"type": "text", "text": text}],
                "structuredContent": {"link": link, "opened": open},
                "isError": false
            }))
        }
        Err(e) => tool_error(&format!("web: {e}")),
    }
}

/// Starts `viberdb web` and waits for its link.
fn start(source: &SourceSpec, open: bool) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = paths::cache_dir().join("web");
    paths::create_private_dir(&dir).map_err(|e| e.to_string())?;
    // what it prints goes to a file: a pipe nobody reads once this call ends would fail its later lines
    let log = dir.join("mcp-web.log");
    let file = fs::File::create(&log).map_err(|e| format!("{}: {e}", log.display()))?;
    let mut c = Command::new(exe);
    c.args(source.args()).args(["web", "--idle", "10"]);
    if !open {
        c.arg("--no-open");
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(file);
    // its own process: it outlives this server, and Ctrl+C of the client does not stop it
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut c, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // CREATE_NO_WINDOW
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    let started = Instant::now();
    loop {
        let text = fs::read_to_string(&log).unwrap_or_default();
        if let Some(link) = link_in(&text) {
            std::thread::spawn(move || child.wait());
            return Ok(link);
        }
        if let Ok(Some(_)) = child.try_wait() {
            let said = text.trim();
            return Err(if said.is_empty() { "viberdb web ended without a link".into() } else { said.into() });
        }
        if started.elapsed() > WAIT {
            return Err("viberdb web gave no link in time; it goes on, see viberdb web --link or try again".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The link of the lines `viberdb web` prints: "the history is at LINK (...)" or "already open at LINK (...)".
fn link_in(text: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let rest = l.split_once("the history is at ").or_else(|| l.split_once("already open at "))?.1;
        let link = rest.split_whitespace().next()?;
        link.starts_with("http").then(|| link.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_of_a_new_or_running_server() {
        let new = "viberdb: the history is at http://127.0.0.1:4242/?key=ab (Ctrl+C stops)\n";
        assert_eq!(link_in(new).as_deref(), Some("http://127.0.0.1:4242/?key=ab"));
        let running = "viberdb: the history is already open at http://127.0.0.1:8423/?key=cd (another viberdb web)";
        assert_eq!(link_in(running).as_deref(), Some("http://127.0.0.1:8423/?key=cd"));
        assert_eq!(link_in("viberdb web: no profile\n"), None);
    }
}
