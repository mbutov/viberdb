//! `install`, `upgrade`, `uninstall`: the binary itself and its files.

use clap::Args;

use super::Status;
use crate::base::config;
use crate::base::error::Result;
use crate::base::paths::show;
use crate::out::Sink;
use crate::setup::{self, agents, bundle, service, user_path};

#[derive(Args)]
pub struct Params {
    /// directory for the command (default $XDG_BIN_HOME or ~/.local/bin)
    #[arg(long, value_name = "DIR")]
    pub dir: Option<String>,
    /// also register a user service started at logon: `backup` keeps the copy in BACKUP_DIR up to date
    #[arg(long, value_name = "KIND", value_parser = ["backup"], requires = "backup_dir")]
    pub service: Option<String>,
    /// with --service backup: the backup directory; it must exist
    #[arg(requires = "service")]
    pub backup_dir: Option<String>,
    /// with --service backup: the least seconds between two updates of the copy, 1-3600 (default 60)
    #[arg(long, value_name = "SECONDS", requires = "service")]
    pub every: Option<u64>,
    /// with --service backup: the service also serves the web interface of the copy on this computer
    /// (`[backup] web`; `viberdb web --link` prints its address)
    #[arg(long, requires = "service")]
    pub web: bool,
    /// with --web: its port (default 8423)
    #[arg(long, value_name = "PORT", requires = "web")]
    pub web_port: Option<u16>,
    /// with --service: print the settings and the service definition, change nothing
    #[arg(long, requires = "service")]
    pub dry_run: bool,
    /// also put the skill of viberdb where agents read skills (~/.claude/skills, ~/.agents/skills)
    #[arg(long)]
    pub skill: bool,
    /// also register the MCP server `viberdb mcp` in this agent (repeatable)
    #[arg(long, value_name = "AGENT", value_parser = setup::agents::AGENTS)]
    pub mcp: Vec<String>,
}

#[derive(Args)]
pub struct UpgradeParams {
    /// this release instead of the newest, e.g. 0.4.0
    #[arg(long, value_name = "TAG")]
    pub version: Option<String>,
    /// download even if it is the same version
    #[arg(long)]
    pub force: bool,
}

#[derive(Args)]
pub struct UninstallParams {
    /// directory of the command (default $XDG_BIN_HOME or ~/.local/bin)
    #[arg(long, value_name = "DIR")]
    pub dir: Option<String>,
    /// keep ~/.cache/viberdb
    #[arg(long)]
    pub keep_cache: bool,
    /// only stop and remove the service of `install --service` (and `[backup]` of config.toml)
    #[arg(long)]
    pub service: bool,
}

pub fn run(p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let bin = setup::bin_dir(p.dir.as_deref());
    let service =
        p.backup_dir.as_deref().map(|d| backup_service(d, p.every, p.web.then_some(p.web_port))).transpose()?;
    if p.dry_run
        && let Some(s) = &service
    {
        return dry_run(s, &bin, sink);
    }
    let got = setup::install(&setup::current_exe()?, &bin)?;
    let data = bundle::data_dir();
    bundle::write_data(&data)?;
    if got.already {
        sink.line(&format!("viberdb {} is installed as {}", setup::VERSION, show(&got.path)))?;
    } else {
        sink.line(&format!("installed viberdb {} as {}", setup::VERSION, show(&got.path)))?;
    }
    sink.line(&format!("its files (documentation) in {}", show(&data)))?;
    // the shortcut that opens the archive (spec 022 FR-025); a system that refuses it is a note
    match setup::shortcut::create(&got.path, &data) {
        Ok(at) => sink.line(&format!("the shortcut: {}", show(&at)))?,
        Err(e) => sink.note(&format!("note: no shortcut: {e}")),
    }
    sink.line(setup::update::WEB_HINT)?;
    setup::update::web_told();
    if let Some(s) = &service {
        register(s, &got.path, sink)?;
    }
    let skills = if p.skill { agents::install_skill()? } else { agents::refresh_skill()? };
    for f in &skills {
        sink.line(&format!("the skill: {}", show(f)))?;
    }
    for agent in &p.mcp {
        sink.line(&format!("MCP server in {}", agents::add_mcp(agent, &got.path)?))?;
    }
    if !p.mcp.is_empty() || p.skill {
        sink.line("agents see it in a new session or after a restart")?;
    }
    path_hint(&bin, &got.path, sink)?;
    Ok(Status::Ok)
}

/// A directory not in PATH: on Windows the default one goes into the user PATH; otherwise a note says
/// how to run the command.
fn path_hint(bin: &std::path::Path, exe: &std::path::Path, sink: &mut dyn Sink) -> Result<()> {
    if setup::in_path(bin) {
        return Ok(());
    }
    if cfg!(windows) && user_path::is_default(bin) {
        let new_terminals = "terminals opened from now on find `viberdb` (this one does not)";
        match user_path::add(bin) {
            Ok(true) => return sink.line(&format!("added {} to the user PATH: {new_terminals}", show(bin))),
            Ok(false) => {
                sink.note(&format!("note: {} is in the user PATH: {new_terminals}", show(bin)));
                return Ok(());
            }
            Err(e) => sink.note(&format!("note: {e}")),
        }
    }
    sink.note(&format!("note: {} is not in PATH: add it to the shell settings or run {}", show(bin), show(exe)));
    Ok(())
}

pub fn upgrade(p: &UpgradeParams, sink: &mut dyn Sink) -> Result<Status> {
    let u = setup::upgrade(&setup::current_exe()?, p.version.as_deref(), p.force)?;
    // an installed viberdb: the new binary writes its own files (documentation)
    if u.changed && bundle::data_dir().join("VERSION").exists() {
        let dir = u.path.parent().map(show).unwrap_or_default();
        let _ = std::process::Command::new(&u.path).args(["install", "--dir", &dir]).output();
    }
    let text = if u.changed && u.from == u.to {
        format!("reinstalled viberdb {} ({})", u.to, show(&u.path))
    } else if u.changed {
        format!("viberdb {} -> {} ({})", u.from, u.to, show(&u.path))
    } else if u.from == u.to {
        format!("viberdb {} is up to date", u.from)
    } else {
        format!("viberdb {} is up to date (newest release: {})", u.from, u.to)
    };
    sink.line(&text)?;
    // the new binary's `install` above put the shortcut; its output is not shown, so say where the history is
    let shortcut = setup::shortcut::location();
    if u.changed && shortcut.exists() {
        sink.line(&format!("the shortcut: {}", show(&shortcut)))?;
        sink.line(setup::update::WEB_HINT)?;
        setup::update::web_told();
    }
    Ok(Status::Ok)
}

pub fn uninstall(p: &UninstallParams, sink: &mut dyn Sink) -> Result<Status> {
    let gone = unregister()?;
    if let Some(f) = &gone {
        sink.line(&format!("stopped the service and removed {}", show(f)))?;
    }
    if p.service {
        if gone.is_none() {
            sink.line("no service to remove")?;
        }
        return Ok(Status::Ok);
    }
    for f in agents::remove_skill()? {
        sink.line(&format!("removed the skill {}", show(&f)))?;
    }
    for line in agents::remove_mcp()? {
        sink.line(&format!("MCP server in {line}"))?;
    }
    let bin = setup::bin_dir(p.dir.as_deref());
    let mut removed = setup::uninstall(&bin, &crate::store::cache::default_dir(), p.keep_cache)?;
    removed.extend(setup::shortcut::remove(&bundle::data_dir())?);
    removed.extend(bundle::remove_data(&bundle::data_dir())?);
    for path in &removed {
        sink.line(&format!("removed {}", show(path)))?;
    }
    let out_of_path = leave_user_path(&bin, sink)?;
    if removed.is_empty() && !out_of_path {
        sink.line("nothing to remove")?;
    }
    let exe = setup::current_exe()?;
    if exe.exists() {
        sink.note(&format!("this binary stays: {}", show(&exe)));
    }
    Ok(Status::Ok)
}

/// Takes the default directory out of the user PATH, where install put it (Windows); true when it was there.
fn leave_user_path(bin: &std::path::Path, sink: &mut dyn Sink) -> Result<bool> {
    if !(cfg!(windows) && user_path::is_default(bin)) {
        return Ok(false);
    }
    match user_path::remove(bin) {
        Ok(true) => sink.line(&format!("removed {} from the user PATH", show(bin))).map(|()| true),
        Ok(false) => Ok(false),
        Err(e) => {
            sink.note(&format!("note: {e}"));
            Ok(false)
        }
    }
}

/// The settings of the backup service: the directory (it must exist) and the pace.
struct BackupService {
    dir: std::path::PathBuf,
    every: u64,
    /// the web interface of the copy, and its port when given
    web: Option<Option<u16>>,
}

fn backup_service(dir: &str, every: Option<u64>, web: Option<Option<u16>>) -> Result<BackupService> {
    let dir = crate::base::paths::abspath(crate::base::paths::expand_user(dir));
    if !dir.is_dir() {
        return crate::base::error::fail(format!(
            "{} does not exist or is not a directory; create it first",
            show(&dir)
        ));
    }
    let every = every.unwrap_or(60);
    if !(1..=3600).contains(&every) {
        return crate::base::error::fail("--every must be between 1 and 3600 seconds");
    }
    Ok(BackupService { dir, every, web })
}

/// The keys of `[backup]` the service writes; the others (the chat filter, own deletions) are the owner's.
const SERVICE_KEYS: [&str; 4] = ["dir", "every", "web", "web_port"];

/// The keys of `[backup]` of config.toml for the service.
fn entries(s: &BackupService) -> Vec<(&'static str, String)> {
    let mut out = vec![("dir", config::quoted(&s.dir.to_string_lossy())), ("every", s.every.to_string())];
    if let Some(port) = s.web {
        out.push(("web", "true".to_string()));
        if let Some(port) = port {
            out.push(("web_port", port.to_string()));
        }
    }
    out
}

fn dry_run(s: &BackupService, bin: &std::path::Path, sink: &mut dyn Sink) -> Result<Status> {
    let os = service::Os::this();
    let exe = bin.join(if cfg!(windows) { "viberdb.exe" } else { "viberdb" });
    let svc = service::definition(os, &service::spec(&exe));
    sink.line(&format!("# {}", show(&config::path())))?;
    sink.line(config::with_table("", "backup", &entries(s)).trim_end())?;
    sink.line(&format!("# {}", show(&svc.file)))?;
    let text = if os == service::Os::Windows {
        let units: Vec<u16> = svc.content[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(&svc.content).into_owned()
    };
    sink.line(text.trim_end())?;
    sink.line("# then")?;
    for cmd in &svc.start {
        sink.line(&cmd.join(" "))?;
    }
    Ok(Status::Ok)
}

/// Writes the settings and the definition and starts the service with the installed binary.
fn register(s: &BackupService, exe: &std::path::Path, sink: &mut dyn Sink) -> Result<()> {
    // a reinstall without --web (or without --web-port) takes the old keys out; the set ones win
    let cfg = config::set_keys("backup", &entries(s), &["web", "web_port"])?;
    let os = service::Os::this();
    let svc = service::definition(os, &service::spec(exe));
    service::register(&svc, os)?;
    sink.line(&format!("the service keeps the backup in {} up to date (at most every {} s)", show(&s.dir), s.every))?;
    sink.line(&format!("settings: [backup] of {}; service: {}", show(&cfg), show(&svc.file)))?;
    let log = match service::log_file(os) {
        Some(f) => show(&f),
        None => format!("journalctl --user -u {}", service::NAME),
    };
    sink.line(&format!("log: {log}; stop and remove it: viberdb uninstall --service"))?;
    Ok(())
}

/// Stops and removes the service and its keys of `[backup]`; the definition removed, if there was one.
fn unregister() -> Result<Option<std::path::PathBuf>> {
    let os = service::Os::this();
    let file = service::file(os);
    if !service::unregister(os)? {
        return Ok(None);
    }
    config::set_keys("backup", &[], &SERVICE_KEYS)?;
    Ok(Some(file))
}
