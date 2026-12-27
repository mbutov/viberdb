//! One server per source (spec 022 FR-024): a running server writes its port and secret into the private
//! cache; `viberdb web` for the same source opens that server instead of starting a second one.

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::base::paths;
use crate::cmd::SourceSpec;

/// The file of the server of `source`: `<cache>/web/<hash of the source>.json`.
fn file(source: &SourceSpec) -> PathBuf {
    let what =
        format!("{:?}|{:?}|{:?}|{:?}|{}", source.at, source.profile, source.account, source.downloads, source.phones);
    let hash: String = Sha256::digest(what.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect();
    paths::cache_dir().join("web").join(format!("{hash}.json"))
}

/// The link of a server of this version already serving `source` (on `port` when one is asked for).
pub fn running(source: &SourceSpec, port: Option<u16>) -> Option<String> {
    let v: Value = serde_json::from_str(&fs::read_to_string(file(source)).ok()?).ok()?;
    let (at, secret) = (u16::try_from(v["port"].as_u64()?).ok()?, v["secret"].as_str()?);
    if v["version"] != env!("CARGO_PKG_VERSION") || port.is_some_and(|p| p != at) {
        return None;
    }
    let host = format!("127.0.0.1:{at}");
    alive(&host, secret).then(|| format!("http://{host}/?key={secret}"))
}

/// Whether the server on `host` answers the key with a session.
pub(super) fn alive(host: &str, secret: &str) -> bool {
    let Ok(addr) = host.parse::<SocketAddr>() else { return false };
    let Ok(mut s) = TcpStream::connect_timeout(&addr, Duration::from_secs(1)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    if write!(s, "GET /?key={secret} HTTP/1.1\r\nHost: {host}\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0u8; 12];
    s.read_exact(&mut head).is_ok() && head.starts_with(b"HTTP/1.1 303")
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
