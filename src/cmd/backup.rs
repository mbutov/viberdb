//! `backup DIR`: make or update the backup copy; `--check [--repair]`.

use std::path::Path;

use clap::Args;

use super::{Ctx, Status};
use crate::backup;
use crate::base::error::{Result, fail};
use crate::base::paths::{self, abspath};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the backup directory; it must exist (with --follow: else `[backup] dir` of config.toml)
    #[arg(required_unless_present = "follow")]
    pub dir: Option<String>,
    /// only the history, no files of messages, thumbnails or avatars
    #[arg(long)]
    pub no_files: bool,
    /// take a non-empty directory that is not a backup yet (its other files are left alone); go on when the
    /// history of the copy is missing or damaged
    #[arg(long)]
    pub force: bool,
    /// check the copy against its manifest instead of updating it
    #[arg(long)]
    pub check: bool,
    /// with --check: remove extra files and copy missing or damaged ones again from the machine
    #[arg(long, requires = "check")]
    pub repair: bool,
    /// merge a source into the copy (repeatable): another backup copy, a profile copy or a plain file
    /// (with --account); what it has and the copy lacks is added, nothing is marked deleted for its absence
    #[arg(long = "add", value_name = "SOURCE", conflicts_with = "check")]
    pub add: Vec<String>,
    /// keep the copy up to date until stopped (Ctrl+C): update it after Viber writes, at most once per --every
    #[arg(long, conflicts_with_all = ["check", "add"])]
    pub follow: bool,
    /// with --follow: the least number of seconds between two updates of the copy, 1-3600 (default
    /// `[backup] every` of config.toml, else 60)
    #[arg(long, value_name = "SECONDS", requires = "follow")]
    pub every: Option<u64>,
    /// write what would go to stdout and stderr into this file instead (appended; for a service)
    #[arg(long, value_name = "FILE", requires = "follow")]
    pub log: Option<String>,
    /// the kinds of chats the copy keeps, instead of `[backup] kinds` (`none`: only those of --include)
    #[arg(long, value_name = "KIND,...", value_delimiter = ',',
          value_parser = ["direct", "group", "community", "none"])]
    pub kinds: Vec<String>,
    /// a chat (id or name) the copy keeps whatever its kind (repeatable), instead of `[backup] include`
    #[arg(long, value_name = "CHAT")]
    pub include: Vec<String>,
    /// a chat (id or name) the copy does not keep (repeatable), instead of `[backup] exclude`
    #[arg(long, value_name = "CHAT")]
    pub exclude: Vec<String>,
    /// with --follow: also serve the web interface of the copy on this computer (instead of `[backup] web`;
    /// `viberdb web --link` prints its address)
    #[arg(long, requires = "follow")]
    pub web: bool,
    /// with --follow: the port of the web interface (instead of `[backup] web_port`, default 8423)
    #[arg(long, value_name = "PORT", requires = "follow")]
    pub web_port: Option<u16>,
    /// report what the chat filter takes and skips, and which chats of the copy it skips; change nothing
    #[arg(long, conflicts_with_all = ["check", "follow", "add"])]
    pub dry_run: bool,
}

impl Params {
    /// The chat filter of the run (spec 021 FR-003): the options when one of them is given, else the config.
    pub(super) fn filter(&self, cfg: &crate::base::config::Config) -> backup::filter::ChatFilter {
        if self.kinds.is_empty() && self.include.is_empty() && self.exclude.is_empty() {
            return backup::filter::ChatFilter::of_config(cfg);
        }
        let kinds =
            (!self.kinds.is_empty()).then(|| self.kinds.iter().filter(|k| *k != "none").cloned().collect::<Vec<_>>());
        backup::filter::ChatFilter { kinds, include: self.include.clone(), exclude: self.exclude.clone() }
    }
}

/// An empty value (a variable of a script that is not set) would be passed over, and the run would write the
/// chats it was to leave out, or into the current directory.
fn check_values(p: &Params) -> Result<()> {
    let empty = |list: &[String]| list.iter().any(|v| v.trim().is_empty());
    for (name, bad) in [
        ("DIR", p.dir.as_deref().is_some_and(|d| d.trim().is_empty())),
        ("--include", empty(&p.include)),
        ("--exclude", empty(&p.exclude)),
        ("--add", empty(&p.add)),
    ] {
        if bad {
            return fail(format!("{name} is empty"));
        }
    }
    Ok(())
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    check_values(p)?;
    if p.follow {
        return super::backup_follow::run(ctx, p, sink);
    }
    let dir = abspath(paths::expand_user(p.dir.as_deref().unwrap_or_default()));
    if p.dry_run {
        let cfg = crate::base::config::strict()?;
        let outcome =
            backup::dry_run(&ctx.profile()?, &dir, (ctx.source.account.as_deref(), ctx.key()?), &p.filter(&cfg))?;
        for line in &outcome.notes {
            sink.note(line);
        }
        for r in &outcome.rows {
            sink.record(&Row { json: r.clone(), text: backup::dry_run_text(r) })?;
        }
        return Ok(Status::Ok);
    }
    let outcome = if p.check { backup::check(&dir, p.repair)? } else { update(ctx, p, &dir)? };
    print(&outcome, sink, |_| true)?;
    Ok(if outcome.failed { Status::Failed } else { Status::Ok })
}

/// One update of the copy in `dir` (a run of `backup DIR`).
pub(super) fn update(ctx: &Ctx, p: &Params, dir: &Path) -> Result<backup::Outcome> {
    let s = &ctx.source;
    let prof = match ctx.profile() {
        Ok(prof) => prof,
        // spec 004 FR-024: the sources alone; the run says the profile is missing
        Err(_) if !p.add.is_empty() => crate::store::profile::Profile::unchecked(
            s.profile.as_deref(),
            s.machine_id.as_deref(),
            s.user.as_deref(),
            s.downloads.as_deref(),
        ),
        Err(e) => return Err(e),
    };
    let add = sources(ctx, &p.add, dir)?;
    let cfg = crate::base::config::strict()?;
    let filter = p.filter(&cfg);
    let opts = backup::Options {
        dir,
        no_files: p.no_files,
        force: p.force,
        account: s.account.as_deref(),
        key: ctx.key()?,
        refresh: s.refresh,
        cache_dir: crate::store::cache::default_dir(),
        add: &add,
        keep_own: cfg.keep_own_deletions,
        forget_in: &cfg.forget_own_deletions_in,
        filter: &filter,
    };
    backup::run(&prof, &opts)
}

/// The notes of a run on stderr, its records (those `keep` takes) on stdout.
pub(super) fn print(
    outcome: &backup::Outcome,
    sink: &mut dyn Sink,
    keep: impl Fn(&serde_json::Map<String, serde_json::Value>) -> bool,
) -> Result<()> {
    for line in &outcome.notes {
        sink.note(line);
    }
    for r in outcome.rows.iter().filter(|r| keep(r)) {
        sink.record(&Row { json: r.clone(), text: backup::row_text(r) })?;
    }
    Ok(())
}

/// The sources of `--add` (spec 004 FR-002, research R3): a backup copy (it has the manifest), a profile
/// copy (it has `config.db`; its caches are synced with its `machine-id` or the global options into a
/// directory of their own), a plain decrypted file (the history of `--account`).
fn sources(ctx: &Ctx, add: &[String], dir: &Path) -> Result<Vec<backup::Source>> {
    let same = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let mut out = Vec::new();
    for a in add {
        let src = abspath(paths::expand_user(a));
        if same(&src) == same(dir) {
            return fail(format!("{} is the copy itself", src.display()));
        }
        if backup::manifest::exists(&src) {
            out.push(backup::Source::Copy(src));
        } else if src.join("config.db").is_file() {
            out.push(backup::Source::ProfileCopy(src.clone(), profile_histories(ctx, &src)?));
        } else if is_sqlite(&src) {
            let Some(acc) = ctx.source.account.clone().filter(|a| !a.is_empty()) else {
                return fail(format!(
                    "{}: a plain file as a source needs --account PHONE (whose history it is)",
                    src.display()
                ));
            };
            out.push(backup::Source::Histories(vec![(acc, src)]));
        } else {
            return fail(format!("{}: not a backup copy, a Viber profile or an SQLite file", src.display()));
        }
    }
    Ok(out)
}

/// The caches of every account of a profile copy, synced into a cache directory of this source (the
/// caches of the profile of the machine are not touched).
fn profile_histories(ctx: &Ctx, path: &Path) -> Result<Vec<(String, std::path::PathBuf)>> {
    let s = &ctx.source;
    let prof = crate::store::profile::Profile::new(
        Some(&path.to_string_lossy()),
        s.machine_id.as_deref(),
        s.user.as_deref(),
        None,
    )?;
    let tag = {
        use md5::{Digest, Md5};
        crate::base::hash::hex(&Md5::digest(path.to_string_lossy().as_bytes()))
    };
    let cache_dir = crate::store::cache::default_dir().join("sources").join(&tag[..16]);
    let mut out = Vec::new();
    for acc in prof.accounts()? {
        let d = crate::store::decrypt::decrypt_in(&cache_dir, &prof, &acc, ctx.key()?, s.refresh)?;
        out.push((acc.id.clone(), d.cache.db.clone()));
    }
    Ok(out)
}

/// Whether `p` is a file that starts with the SQLite header (a plain copy).
fn is_sqlite(p: &Path) -> bool {
    use std::io::Read;
    let mut head = [0u8; 16];
    std::fs::File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == b"SQLite format 3\0"
}
