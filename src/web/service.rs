//! The web interface the backup service serves (spec 022 User Story 8): `backup --follow` with `[backup] web`
//! (or `--web`) serves its copy on a fixed loopback port with the kept secret, in a thread beside the loop that
//! keeps the copy; an upgrade from the page stops the process, and the service manager starts the new binary.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

use super::api::Api;
use super::{Server, accept, bind, instance, kept};
use crate::base::config;
use crate::base::error::Result;
use crate::base::interrupt;
use crate::cmd::{At, SourceSpec};

/// An upgrade from the page replaced the binary of the service: the process ends to be started again.
static UPGRADED: AtomicBool = AtomicBool::new(false);

/// Whether the service's server asked the process to end for an upgrade.
pub fn upgraded() -> bool {
    UPGRADED.load(Ordering::SeqCst)
}

/// The source of the copy in `dir`.
fn copy(dir: PathBuf) -> SourceSpec {
    SourceSpec {
        at: At::Backup(dir),
        profile: None,
        account: None,
        machine_id: None,
        user: None,
        key: None,
        downloads: None,
        refresh: false,
        // the pages show every phone (as `serve`)
        phones: true,
    }
}

/// Starts the server of the copy in `dir` on `port` (default `[backup] web_port`, else 8423) in a thread; its
/// address (without the secret: it goes to a log) once the port is bound.
pub fn start_service(dir: PathBuf, port: Option<u16>) -> Result<String> {
    let (cfg, _) = config::load();
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port.unwrap_or_else(|| kept::port(&cfg))));
    let listener = bind(addr)?;
    let secret = kept::load_or_make()?;
    let source = copy(dir);
    let record = instance::record(&source, addr.port(), &secret);
    let api = Api { source, refresh: AtomicBool::new(false) };
    let server = Arc::new(Server::new(api, addr, secret, true));
    // the icon in the tray of Windows (FR-026): a click opens the archive
    let opener = server.clone();
    super::tray::start_tray(Box::new(move || opener.code_link().ok()));
    thread::spawn(move || {
        let _record = record;
        let _ = accept(&listener, &server, None);
        if server.restart.load(Ordering::SeqCst) {
            UPGRADED.store(true, Ordering::SeqCst);
            interrupt::request_stop();
        }
    });
    Ok(format!("http://{addr}/"))
}

/// The service's server when it runs with the kept secret.
pub fn running() -> Option<instance::Running> {
    let (cfg, _) = config::load();
    let secret = kept::read()?;
    let host = format!("127.0.0.1:{}", kept::port(&cfg));
    instance::alive(&host, &secret).then_some(instance::Running { host, secret })
}

/// `viberdb web --link` (`renew`: `--new-secret`): the link of the service's server and whether it runs now.
pub fn service_link(renew: bool) -> Result<(String, bool)> {
    let (cfg, _) = config::load();
    let secret = if renew { kept::renew()? } else { kept::load_or_make()? };
    let port = kept::port(&cfg);
    Ok((kept::link(port, &secret), instance::alive(&format!("127.0.0.1:{port}"), &secret)))
}
