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
pub use crate::export::Step;
use crate::export::{Event, Listener, Summary};
use crate::history::Chat;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// chats: id, name, part of the name or phone of a direct chat
    #[arg(required = true, value_name = "CHAT")]
    pub chats: Vec<String>,
    /// the export directory (created private when missing; an export there is updated)
    #[arg(short = 'o', long = "output", value_name = "DIR")]
    pub output: String,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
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
    let mut notes = Vec::new();
    let sum = export_with(ctx, p, sink, |src, chats, opts| {
        export::run(src, chats, opts, &mut |e| {
            if let Event::Note(n) = e {
                notes.push(n.to_string());
            }
            Ok(())
        })
    })?;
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

/// The export for an archive (the web interface): what `run` generates goes into the directory of `p`, a new one;
/// the files of messages and the avatars are not copied, but returned as (name in the export, where the file is).
/// `step` hears how far it is; its error stops the export.
pub fn plan(
    ctx: &Ctx,
    p: &Params,
    sink: &mut dyn Sink,
    step: &mut dyn FnMut(Step) -> Result<()>,
) -> Result<(Summary, Vec<(String, PathBuf)>)> {
    let tell: &mut Listener<'_> = &mut |e| match e {
        Event::Note(_) => Ok(()),
        Event::Step(s) => step(s),
    };
    export_with(ctx, p, sink, |src, chats, opts| export::plan(src, chats, opts, tell))
}

/// Opens the history and gives `export` its source, the chats and the options of `p`.
fn export_with<T>(
    ctx: &Ctx,
    p: &Params,
    sink: &mut dyn Sink,
    export: impl FnOnce(&export::Source<'_>, &[Chat], &export::Options<'_>) -> Result<T>,
) -> Result<T> {
    let o = ctx.open(sink)?;
    let mut chats: Vec<Chat> = Vec::new();
    for c in &p.chats {
        let chat = o.data.resolve_chat(c)?;
        // named twice (by its id and its name): exported once
        if !chats.iter().any(|x| x.id == chat.id) {
            chats.push(chat);
        }
    }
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
    export(&src, &chats, &opts)
}
