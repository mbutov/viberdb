//! `decrypt [-o FILE]`: the path of the synced cache, or a plain copy written into FILE.

use clap::Args;

use super::{Ctx, Status};
use crate::base::error::Result;
use crate::base::paths::{abspath, show};
use crate::out::Sink;
use crate::store::cache;
use crate::store::decrypt::{check_output, decrypt};

#[derive(Args)]
pub struct Params {
    /// output file (default: only the cache in ~/.cache/viberdb); never inside the Viber profile
    #[arg(short, long, value_name = "FILE")]
    pub output: Option<String>,
    /// replace an existing output file that is not an SQLite database
    #[arg(long)]
    pub force: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let s = &ctx.source;
    let key = s.key()?;
    let prof = s.profile()?;
    let acc = prof.account(s.account.as_deref())?;
    let target = p.output.as_deref().map(abspath);
    if let Some(t) = &target {
        check_output(&prof, t, p.force)?;
    }
    let d = decrypt(&prof, &acc, key, s.refresh)?;
    if let Some(w) = d.lag() {
        sink.note(&w);
    }
    let path = match &target {
        Some(t) => {
            cache::copy_to(&d.cache, t)?;
            t.clone()
        }
        None => d.path().to_path_buf(),
    };
    sink.line(&show(&path))?;
    sink.note(&format!("key scheme: {}", d.key_scheme));
    Ok(Status::Ok)
}
