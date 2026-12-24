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
    /// merge another backup copy into this one (repeatable): what it has and this one lacks is added,
    /// nothing is marked deleted for its absence there
    #[arg(long = "add", value_name = "SOURCE", conflicts_with = "check")]
    pub add: Vec<String>,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let s = &ctx.source;
    let dir = abspath(paths::expand_user(&p.dir));
    let outcome = if p.check {
        backup::check(&dir, p.repair)?
    } else {
        let prof = ctx.profile()?;
        let add = sources(&p.add, &dir)?;
        let opts = backup::Options {
            dir: &dir,
            no_files: p.no_files,
            force: p.force,
            account: s.account.as_deref(),
            key: ctx.key()?,
            refresh: s.refresh,
            cache_dir: crate::store::cache::default_dir(),
            add: &add,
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

/// The sources of `--add`: backup copies other than DIR (spec 004; a profile copy and a plain file come
/// later).
fn sources(add: &[String], dir: &std::path::Path) -> Result<Vec<std::path::PathBuf>> {
    let mut out = Vec::new();
    for a in add {
        let src = abspath(paths::expand_user(a));
        if !backup::manifest::exists(&src) {
            return crate::base::error::fail(format!(
                "{}: not a backup copy of viberdb; --add takes a backup copy for now",
                src.display()
            ));
        }
        let same = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        if same(&src) == same(dir) {
            return crate::base::error::fail(format!("{} is the copy itself", src.display()));
        }
        out.push(src);
    }
    Ok(out)
}
