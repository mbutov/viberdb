//! `install`, `upgrade`, `uninstall`: the binary itself and its files.

use clap::Args;

use super::Status;
use crate::base::error::Result;
use crate::base::paths::show;
use crate::out::Sink;
use crate::setup::{self, bundle};

#[derive(Args)]
pub struct Params {
    /// directory for the command (default $XDG_BIN_HOME or ~/.local/bin)
    #[arg(long, value_name = "DIR")]
    pub dir: Option<String>,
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
}

pub fn run(p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let bin = setup::bin_dir(p.dir.as_deref());
    let got = setup::install(&setup::current_exe()?, &bin)?;
    let data = bundle::data_dir();
    bundle::write_data(&data)?;
    if got.already {
        sink.line(&format!("viberdb {} is installed as {}", setup::VERSION, show(&got.path)))?;
    } else {
        sink.line(&format!("installed viberdb {} as {}", setup::VERSION, show(&got.path)))?;
    }
    sink.line(&format!("its files (documentation) in {}", show(&data)))?;
    if !setup::in_path(&bin) {
        sink.note(&format!(
            "note: {} is not in PATH: add it to the shell settings or run {}",
            show(&bin),
            show(&got.path)
        ));
    }
    Ok(Status::Ok)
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
    Ok(Status::Ok)
}

pub fn uninstall(p: &UninstallParams, sink: &mut dyn Sink) -> Result<Status> {
    let bin = setup::bin_dir(p.dir.as_deref());
    let mut removed = setup::uninstall(&bin, &crate::store::cache::default_dir(), p.keep_cache)?;
    removed.extend(bundle::remove_data(&bundle::data_dir())?);
    for path in &removed {
        sink.line(&format!("removed {}", show(path)))?;
    }
    if removed.is_empty() {
        sink.line("nothing to remove")?;
    }
    let exe = setup::current_exe()?;
    if exe.exists() {
        sink.note(&format!("this binary stays: {}", show(&exe)));
    }
    Ok(Status::Ok)
}
