//! One server per source (spec 022 FR-024): a running server writes its port and secret into the private
//! cache; `viberdb web` for the same source opens that server instead of starting a second one.

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::code;
use crate::base::paths;
use crate::cmd::{At, SourceSpec};

/// The file of the server of `source`: `<cache>/web/<hash of the source>.json`. Its paths are taken in full: the same
/// relative path names another history in another directory.
fn file(source: &SourceSpec) -> PathBuf {
    let full = |p: &Path| paths::resolve(&paths::abspath(p));
    let given = |p: &Option<String>| p.as_deref().map(|p| full(&paths::expand_user(p)));
    let at = match &source.at {
        At::Live => At::Live,
        At::Plain(p) => At::Plain(full(p)),
        At::Backup(p) => At::Backup(full(p)),
    };
    let what = format!(
        "{at:?}|{:?}|{:?}|{:?}|{}",
        given(&source.profile),
        source.account,
        given(&source.downloads),
        source.phones
    );
    let hash: String = Sha256::digest(what.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    paths::cache_dir().join("web").join(format!("{hash}.json"))
}

/// A server running on this computer, found by its record or by the kept secret of the service.
pub struct Running {
    pub host: String,
    pub secret: String,
}

impl Running {
    /// The link with the secret (it opens sessions as long as the server keeps the secret).
    pub fn link(&self) -> String {
        format!("http://{}/?key={}", self.host, self.secret)
    }

    /// A link that opens one session, for the browser: a code the server gives to a request signed with the
    /// secret, after it proved that it holds the secret too.
    pub fn code_link(&self) -> Option<String> {
        let nonce = code::nonce().ok()?;
        let mac = code::mac(&self.secret, &format!("code:{nonce}"));
        let body = get(&self.host, &format!("/code?nonce={nonce}&mac={mac}"))?;
        let (proof, c) = body.split_once(' ')?;
        let real = proof == code::mac(&self.secret, &format!("proof:{nonce}"));
        (real && !c.is_empty() && c.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| format!("http://{}/?code={c}", self.host))
    }
}

/// The server of this version already serving `source` (on `port` when one is asked for).
pub fn running(source: &SourceSpec, port: Option<u16>) -> Option<Running> {
    let v: Value = serde_json::from_str(&fs::read_to_string(file(source)).ok()?).ok()?;
    let (at, secret) = (u16::try_from(v["port"].as_u64()?).ok()?, v["secret"].as_str()?);
    if v["version"] != env!("CARGO_PKG_VERSION") || port.is_some_and(|p| p != at) {
        return None;
    }
    let host = format!("127.0.0.1:{at}");
    alive(&host, secret).then(|| Running { host, secret: secret.to_string() })
}

/// Whether the server on `host` holds `secret`: it answers a nonce with its keyed hash (the secret is not sent:
/// another program may hold the port).
pub(super) fn alive(host: &str, secret: &str) -> bool {
    let Ok(nonce) = code::nonce() else { return false };
    get(host, &format!("/proof?nonce={nonce}")).is_some_and(|p| p == code::mac(secret, &format!("proof:{nonce}")))
}

/// The body of a 200 answer of the server on `host` to `GET path`.
fn get(host: &str, path: &str) -> Option<String> {
    let addr = host.parse::<SocketAddr>().ok()?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(1)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n").ok()?;
    let mut answer = Vec::new();
    s.take(64 * 1024).read_to_end(&mut answer).ok()?;
    let text = String::from_utf8(answer).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.1 200").then(|| body.trim().to_string())
}

/// The record of this server; removed when the server stops (unless a restarted one took it over).
pub struct Instance {
    path: PathBuf,
}

/// Writes the record of the server of `source` on `port` with `secret` (a file only the owner reads).
pub fn record(source: &SourceSpec, port: u16, secret: &str) -> Option<Instance> {
    let path = file(source);
    let dir = path.parent()?;
    paths::create_private_dir(dir).ok()?;
    let text = json!({"pid": std::process::id(), "port": port, "secret": secret, "version": env!("CARGO_PKG_VERSION")});
    let tmp = dir.join(format!(".{}.part", std::process::id()));
    fs::write(&tmp, text.to_string()).ok()?;
    paths::chmod(&tmp, 0o600).ok()?;
    fs::rename(&tmp, &path).ok()?;
    Some(Instance { path })
}

impl Drop for Instance {
    fn drop(&mut self) {
        let mine = fs::read_to_string(&self.path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v["pid"].as_u64() == Some(u64::from(std::process::id())));
        if mine {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_path_and_the_full_one_are_one_source() {
        let source = |at: At, profile: Option<&str>| SourceSpec {
            at,
            profile: profile.map(str::to_string),
            account: None,
            machine_id: None,
            user: None,
            key: None,
            downloads: None,
            refresh: false,
            phones: true,
        };
        let here = std::env::current_dir().unwrap();
        let full = here.join("src");
        let live = |p: &str| file(&source(At::Live, Some(p)));
        assert_eq!(live("src"), live(full.to_str().unwrap()));
        assert_eq!(live("src/"), live("./src"));
        assert_ne!(live("src"), live("src/web"), "another directory");
        assert_ne!(live("src"), file(&source(At::Live, None)));
        let plain = |p: PathBuf| file(&source(At::Plain(p), None));
        assert_eq!(plain("no.db".into()), plain(here.join("no.db")), "also a file that is not there");
    }
}
