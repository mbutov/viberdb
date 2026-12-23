//! `backup DIR`: make or update the backup copy; `--check [--repair]`.

use clap::Args;

use super::{Ctx, Status};
use crate::backup;
use crate::base::error::Result;
use crate::base::paths::{self, abspath};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the backup directory; it must exist
    pub dir: String,
    /// only the history, no files of messages, thumbnails or avatars
    #[arg(long)]
    pub no_files: bool,
    /// take a non-empty directory that is not a backup yet (its other files are left alone)
    #[arg(long)]
    pub force: bool,
    /// check the copy against its manifest instead of updating it
    #[arg(long)]
    pub check: bool,
    /// with --check: remove extra files and copy missing or damaged ones again from the machine
    #[arg(long, requires = "check")]
    pub repair: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let s = &ctx.source;
    let dir = abspath(paths::expand_user(&p.dir));
    let outcome = if p.check {
        backup::check(&dir, p.repair)?
    } else {
        let prof = ctx.profile()?;
        let opts = backup::Options {
            dir: &dir,
            no_files: p.no_files,
            force: p.force,
            account: s.account.as_deref(),
            key: ctx.key()?,
            refresh: s.refresh,
            cache_dir: crate::store::cache::default_dir(),
        };
        backup::run(&prof, &opts)?
    };
    for line in &outcome.notes {
        sink.note(line);
    }
    for r in &outcome.rows {
        sink.record(&Row { json: r.clone(), text: backup::row_text(r) })?;
    }
    Ok(if outcome.failed { Status::Failed } else { Status::Ok })
}
