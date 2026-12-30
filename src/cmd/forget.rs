//! `forget DIR`: chosen messages leave a backup copy and the deletion journal of the cache (spec 020 US2).

use std::collections::{BTreeSet, HashSet};

use clap::Args;

use super::{Ctx, Status, time_arg};
use crate::backup;
use crate::base::error::{Result, fail};
use crate::base::json::plain;
use crate::base::paths::{abspath, expand_user};
use crate::history::Message;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the backup copy (made by `viberdb backup DIR`)
    #[arg(value_name = "DIR", required_unless_present = "exports")]
    pub dir: Option<String>,
    /// a chat: id, name, part of the name or phone of a direct chat (repeatable); with several accounts in the copy
    /// that have it, name one with --account
    #[arg(long, value_name = "CHAT")]
    pub chat: Vec<String>,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// one message by its token (repeatable)
    #[arg(long = "message", value_name = "TOKEN")]
    pub messages: Vec<i64>,
    /// only what the owner deleted: deleted for themselves, or their own message deleted for everyone
    #[arg(long)]
    pub deleted_by_me: bool,
    /// the chats of a kind (repeatable): direct, group, community
    #[arg(long = "kind", value_name = "KIND", value_parser = ["direct", "group", "community"])]
    pub kinds: Vec<String>,
    /// the chats the chat filter of the backup (`[backup] kinds`, `include`, `exclude`) does not take
    #[arg(long)]
    pub excluded: bool,
    /// the messages no profile showed: those `backup --add` brought
    #[arg(long)]
    pub from_sources: bool,
    /// the messages a source brought, as it was given to `backup --add` (repeatable; see `info --backup`)
    #[arg(long = "origin", value_name = "SOURCE")]
    pub origins: Vec<String>,
    /// only the copied files and thumbnails of the chosen messages; the messages stay, and `backup` does not
    /// copy those files again
    #[arg(long)]
    pub files_only: bool,
    /// an export directory (made by `viberdb export`) to forget the messages in too (repeatable)
    #[arg(long = "export", value_name = "DIR")]
    pub exports: Vec<String>,
    /// print what would be removed, change nothing
    #[arg(long)]
    pub dry_run: bool,
}

/// A filter given without a value (a variable of a script that is not set) would choose everything.
fn check_values(p: &Params, account: Option<&String>) -> Result<()> {
    let lists = [("--chat", &p.chat), ("--origin", &p.origins)];
    let one = [("--since", p.since.as_ref()), ("--until", p.until.as_ref()), ("--account", account)];
    let empty = |s: &String| s.trim().is_empty();
    let list = lists.iter().find(|(_, l)| l.iter().any(empty)).map(|(o, _)| *o);
    match list.or_else(|| one.iter().find(|(_, t)| t.is_some_and(empty)).map(|(o, _)| *o)) {
        Some(option) => fail(format!("{option} is empty; nothing was removed")),
        None => Ok(()),
    }
}

/// The chats of `--chat` in each export of `--export`. A name neither the copy nor an export has, that means
/// several chats, or that several accounts have (an id is a number of its own in each), is an error before
/// anything is removed.
fn chats_in_exports(p: &Params, account: Option<&str>) -> Result<Vec<HashSet<i64>>> {
    let mut holders = vec![BTreeSet::new(); p.chat.len()];
    if let Some(d) = &p.dir {
        holders = backup::forget::holders(&abspath(expand_user(d)), account, &p.chat)?;
    }
    let mut out = Vec::new();
    for e in &p.exports {
        let dir = abspath(expand_user(e));
        let of = crate::export::account_of(&dir)?;
        if let Some(a) = account.filter(|a| !of.is_empty() && of != *a) {
            return fail(format!("{} is an export of another account, not of {a}; nothing was removed", dir.display()));
        }
        let mut ids = HashSet::new();
        for (c, found) in p.chat.iter().zip(&mut holders) {
            if let Some(id) = crate::export::find_chat(&dir, c)? {
                ids.insert(id);
                found.insert(of.clone());
            }
        }
        out.push(ids);
    }
    for (c, found) in p.chat.iter().zip(&holders) {
        check_holders(c, found, p.dir.is_some())?;
    }
    Ok(out)
}

/// One account has the chat `c`; `copy`: a backup copy was looked at, not only exports.
fn check_holders(c: &str, found: &BTreeSet<String>, copy: bool) -> Result<()> {
    // an export that does not say its account is of no other one
    let accounts: Vec<&str> = found.iter().map(String::as_str).filter(|a| !a.is_empty()).collect();
    if accounts.len() > 1 {
        let list = accounts.join(", ");
        return fail(format!(
            "'{c}' is a chat in several accounts ({list}); choose one with --account; nothing was removed"
        ));
    }
    match (found.is_empty(), copy) {
        (false, _) => Ok(()),
        (true, true) => fail(format!("no chat matches '{c}'; see `viberdb --backup DIR chats`; nothing was removed")),
        (true, false) => {
            fail(format!("no chat matches '{c}' (an export knows its chats by id and name); nothing was removed"))
        }
    }
}

/// At least one filter is given, and those of the copy alone (spec 021) only for the copy.
fn check_given(p: &Params) -> Result<()> {
    let copy_only = !p.kinds.is_empty() || p.excluded || p.from_sources || !p.origins.is_empty() || p.files_only;
    let given = !p.chat.is_empty()
        || p.since.is_some()
        || p.until.is_some()
        || !p.messages.is_empty()
        || p.deleted_by_me
        || !p.kinds.is_empty()
        || p.excluded
        || p.from_sources
        || !p.origins.is_empty();
    if !given {
        return fail(
            "forget needs at least one of --chat, --since, --until, --message, --deleted-by-me, --kind, --excluded, \
             --from-sources, --origin",
        );
    }
    if copy_only && (!p.exports.is_empty() || p.dir.is_none()) {
        return fail(
            "--kind, --excluded, --from-sources, --origin and --files-only apply to the backup copy only, not to --export",
        );
    }
    Ok(())
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let account = ctx.source.account.as_ref();
    check_values(p, account)?;
    let account = account.map(|a| a.trim().trim_start_matches('+'));
    check_given(p)?;
    let in_exports = chats_in_exports(p, account)?;
    // only --excluded asks the config
    let cfg = if p.excluded { crate::base::config::strict()? } else { crate::base::config::load().0 };
    let config = backup::filter::ChatFilter::of_config(&cfg);
    let origins: Vec<String> = p.origins.iter().map(|o| crate::base::paths::show(&abspath(expand_user(o)))).collect();
    let filter = backup::forget::Filter {
        account,
        chats: &p.chat,
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        tokens: &p.messages,
        deleted_by_me: p.deleted_by_me,
        kinds: &p.kinds,
        excluded: p.excluded,
        from_sources: p.from_sources,
        origins: &origins,
        files_only: p.files_only,
        config: &config,
    };
    let mut rows = Vec::new();
    let mut failed = false;
    if let Some(d) = &p.dir {
        let dir = abspath(expand_user(d));
        let outcome = backup::forget::run(&dir, &filter, p.dry_run, &crate::store::cache::default_dir())?;
        for line in &outcome.notes {
            sink.note(line);
        }
        rows = outcome.rows;
        failed = outcome.failed;
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    for (e, chats) in p.exports.iter().zip(&in_exports) {
        let dir = abspath(expand_user(e));
        let pick = |chat, m: &Message| (p.chat.is_empty() || chats.contains(&chat)) && filter.picks(m);
        for f in crate::export::forget(&dir, &pick, p.dry_run, &now)? {
            for (path, e) in &f.left {
                sink.note(&format!("viberdb: {}: {e}; it stays, delete it", crate::base::paths::show(path)));
                failed = true;
            }
            let mut r = serde_json::Map::new();
            r.insert("account".into(), crate::base::paths::show(&dir).into());
            r.insert("place".into(), format!("export chat {}", f.chat).into());
            r.insert("removed".into(), f.messages.into());
            r.insert("files".into(), f.files.into());
            rows.push(r);
        }
    }
    let verb = if p.dry_run { "would remove" } else { "removed" };
    for r in &rows {
        let f = |k: &str| plain(r.get(k).unwrap_or(&serde_json::Value::Null));
        let text = format!("{}: {}: {verb} {}", f("account"), f("place"), f("removed"));
        sink.record(&Row { json: r.clone(), text })?;
    }
    Ok(if failed { Status::Failed } else { Status::Ok })
}
