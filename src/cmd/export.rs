//! `export CHAT... -o DIR`: chats into a directory a browser opens without viberdb (spec 003).

use std::collections::HashMap;
use std::path::PathBuf;

use clap::Args;

use super::ctx::Origin;
use super::{Ctx, Status, time_arg};
use crate::backup;
use crate::base::error::Result;
use crate::base::paths::{abspath, expand_user};
use crate::export;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// chats: id, name, part of the name or phone of a direct chat
    #[arg(required = true, value_name = "CHAT")]
    pub chats: Vec<String>,
    /// the export directory (created private when missing; an export there is updated)
    #[arg(short = 'o', long = "output", value_name = "DIR")]
    pub output: String,
    /// YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// only messages deleted in Viber (marked in a backup copy) and their files
    #[arg(long)]
    pub deleted: bool,
    /// write into a non-empty directory that is not an export (its other files are left alone)
    #[arg(long)]
    pub force: bool,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let chats = p.chats.iter().map(|c| o.data.resolve_chat(c)).collect::<Result<Vec<_>>>()?;
    let att = o.attachments();
    if att.is_none() {
        sink.note("viberdb: a plain copy has no files: the export has the messages only (no_profile)");
    }
    let (profile, account) = match &o.origin {
        Origin::Live(l) => (Some(l.profile.path.clone()), l.account.id.clone()),
        Origin::Backup { entry, .. } => (None, entry.id.clone()),
        Origin::Plain => (None, ctx.source.account.clone().unwrap_or_default()),
    };
    let avatars: HashMap<String, PathBuf> = match &o.origin {
        Origin::Live(l) => o.data.avatar_files(&l.account.dir)?.into_iter().collect(),
        Origin::Backup { dir, entry } => backup::manifest::avatar_files(dir, &entry.files),
        Origin::Plain => HashMap::new(),
    };
    let src = export::Source {
        data: &o.data,
        attachments: att.as_ref(),
        profile: profile.as_deref(),
        account: &account,
        avatars: &avatars,
    };
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let dir = abspath(expand_user(&p.output));
    // the warning of a config viberdb cannot read is printed by the entry of the program
    let (cfg, _) = crate::base::config::load();
    let opts = export::Options {
        dir: &dir,
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        deleted: p.deleted,
        force: p.force,
        now: &now,
        keep_own: cfg.keep_own_deletions,
        forget_in: &cfg.forget_own_deletions_in,
    };
    let mut notes = Vec::new();
    let sum = export::run(&src, &chats, &opts, &mut |n| notes.push(n.to_string()))?;
    for n in &notes {
        sink.note(n);
    }
    let text = format!(
        "{}: {} chats, {} messages, files copied {}, already there {}, not in the export {}",
        crate::base::paths::show(&sum.path),
        sum.chats,
        sum.messages,
        sum.files.files,
        sum.files.already,
        sum.files.missing
    );
    sink.record(&Row { json: sum.json(), text })?;
    Ok(Status::Ok)
}
