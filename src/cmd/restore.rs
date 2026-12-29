//! `--backup DIR restore -o FILE` (spec 023): a database for Viber, made of that of the profile and of what only
//! the backup copy has. viberdb writes FILE and says how to put it in place; the profile and the copy stay as
//! they are.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use clap::Args;
use serde_json::Value;

use super::{At, Ctx, Status, time_arg};
use crate::backup;
use crate::backup::history::restore::{Pair, Proof, Restored, Wanted, restore};
use crate::base::error::{Result, fail};
use crate::base::paths::{abspath, expand_user, show};
use crate::history::Data;
use crate::out::{Row, Sink};
use crate::store::cache;
use crate::store::decrypt::{check_output, decrypt};
use crate::store::profile::{Account, Profile};

/// Viber wrote so recently that it surely runs.
const JUST_NOW: Duration = Duration::from_secs(120);

#[derive(Args)]
pub struct Params {
    /// the file to write: a plain database Viber takes in place of its viber.db; never inside the Viber profile
    #[arg(short, long, value_name = "FILE", required_unless_present = "dry_run")]
    pub output: Option<String>,
    /// print what would be added and what is left out, write nothing
    #[arg(long)]
    pub dry_run: bool,
    /// bring back the messages the owner deleted in Viber too (not those deleted for everyone)
    #[arg(long)]
    pub with_deleted: bool,
    /// join the two one-to-one chats of a person Viber keeps as two contacts, when the copy proves it is one
    /// person; without it they are only printed
    #[arg(long)]
    pub join_chats: bool,
    /// only this chat of the copy: id, name, part of the name or phone of a direct chat (repeatable)
    #[arg(long, value_name = "CHAT")]
    pub chat: Vec<String>,
    /// only from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// only up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let At::Backup(dir) = &ctx.source.at else {
        return fail("restore takes the history from a backup copy: viberdb --backup DIR restore -o FILE");
    };
    let key = ctx.key()?;
    let profile = ctx.profile()?;
    let account = ctx.account(&profile)?;
    let output = p.output.as_deref().filter(|_| !p.dry_run).map(|o| abspath(expand_user(o)));
    if let Some(out) = &output {
        check_new_file(&profile, dir, out)?;
    }
    let (history, _) = backup::open(dir, Some(&account.id))?;
    let wanted = Wanted {
        deleted: p.with_deleted,
        join: p.join_chats,
        chats: chats(&history, &account, &p.chat)?,
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
    };
    let d = decrypt(&profile, &account, key, ctx.source.refresh)?;
    if let (Some(w), Some(_)) = (d.lag(), &output) {
        return fail(format!("{}; quit Viber and run it again", w.trim_start_matches("viberdb: ")));
    }
    let mut con = cache::in_memory(&d.cache)?;
    let done = restore(&mut con, &history, &account.id, &wanted)?;
    if let Some(out) = &output {
        cache::write_out(&mut con, out)?;
    }
    report(&done, sink)?;
    if just_written(&account) {
        sink.note(
            "viberdb: Viber is running: what it writes from now on is not in the file; quit it and run this again",
        );
    }
    match &output {
        Some(out) => steps(out, &account, sink),
        None => sink.note("viberdb: a dry run, no file was written"),
    }
    Ok(Status::Ok)
}

/// The output is a new file outside of the profile and of the copy.
fn check_new_file(profile: &Profile, copy: &Path, out: &Path) -> Result<()> {
    check_output(profile, out, false)?;
    if out.exists() {
        return fail(format!("{} exists already; choose another file", show(out)));
    }
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if out.parent().is_some_and(|d| real(d).starts_with(real(copy))) {
        return fail(format!("{} is inside the backup copy; choose another file", show(out)));
    }
    Ok(())
}

/// The ids of the chats of `--chat` in the copy; None without the option.
fn chats(history: &Path, account: &Account, named: &[String]) -> Result<Option<HashSet<i64>>> {
    if named.is_empty() {
        return Ok(None);
    }
    let data = Data::open(history, Some(&account.id))?;
    named.iter().map(|c| data.resolve_chat(c).map(|c| c.id)).collect::<Result<_>>().map(Some)
}

/// Whether Viber wrote into the journal of its database a moment ago.
fn just_written(account: &Account) -> bool {
    let mut wal = account.db.clone().into_os_string();
    wal.push("-wal");
    let written = std::fs::metadata(PathBuf::from(wal)).and_then(|m| m.modified());
    written.is_ok_and(|t| t.elapsed().is_ok_and(|e| e < JUST_NOW))
}

/// The counts, a record each: what was added, what was left out and why, the split chats.
fn report(done: &Restored, sink: &mut dyn Sink) -> Result<()> {
    sink.columns(&["what", "count", "chats", "name"]);
    let gone = done.files.iter().filter(|f| !Path::new(f).exists()).count();
    let counts = [
        ("messages", done.messages, "messages added"),
        ("reactions", done.reactions, "reactions added"),
        ("chats", done.chats, "chats added"),
        ("contacts", done.contacts, "contacts added"),
        ("left_deleted", done.deleted, "left out: deleted by you in Viber (--with-deleted takes them)"),
        ("left_deleted_everyone", done.deleted_everyone, "left out: deleted for everyone"),
        ("left_community", done.posts, "left out: posts of communities and channels Viber has"),
        ("unread", done.unread, "added messages Viber will show as unread"),
        ("missing_files", i64::try_from(gone).unwrap_or(i64::MAX), "added messages whose file is not on this computer"),
    ];
    for (what, count, text) in counts {
        let mut json = serde_json::Map::new();
        json.insert("what".into(), what.into());
        json.insert("count".into(), count.into());
        sink.record(&Row { json, text: format!("{text}: {count}") })?;
    }
    done.pairs.iter().try_for_each(|p| sink.record(&pair_row(p)))
}

fn pair_row(p: &Pair) -> Row {
    let (what, text) = match (p.joined, p.proof) {
        (true, _) => ("joined", "joined, one person"),
        (false, Proof::Copy) => ("split", "one person, two chats (--join-chats joins them)"),
        (false, Proof::Name) => ("same_name", "the same name, not proved to be one person: not joined"),
    };
    let mut json = serde_json::Map::new();
    json.insert("what".into(), what.into());
    json.insert("count".into(), p.messages.into());
    json.insert("chats".into(), Value::from(vec![p.chats.0, p.chats.1]));
    json.insert("name".into(), p.name.clone().into());
    Row { json, text: format!("{text}: chats {} and {} {}", p.chats.0, p.chats.1, p.name) }
}

/// How to put the file in place and how to go back.
fn steps(out: &Path, account: &Account, sink: &mut dyn Sink) {
    let dir = show(&account.dir);
    sink.note(&format!(
        "viberdb: the database for Viber is in {}. viberdb does not change Viber; to put it in place:\n\
         1. Quit Viber (from its icon in the tray or the menu bar; closing the window is not enough). If Viber was \
         running until now, make the file again after that.\n\
         2. Copy viber.db, viber.db-wal and viber.db-shm from {dir} to a safe place.\n\
         3. Delete these three files there and put {} in their place under the name viber.db.\n\
         4. Start Viber: it encrypts the file and shows the history.\n\
         To go back: quit Viber, delete the three files and put back those of step 2.",
        show(out),
        show(out)
    ));
}
