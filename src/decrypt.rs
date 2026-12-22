//! Snapshot of viber.db, key selection and export into a plain SQLite file via viberdb-unsee (unsee/).

use std::env;
use std::fs::{self, File};
use std::io::{self, Read};
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::bundle;
use crate::error::{Error, IoContext, Result, fail};
use crate::keys;
use crate::out::json_line;
use crate::paths::{self, show};
use crate::platform;
use crate::profile::{Account, Profile};

/// Unsee source and its build script travel inside the binary, so a local build needs no checkout.
const SRC: &[u8] = include_bytes!("../unsee/unsee.cpp");
const BUILD_SH: &[u8] = include_bytes!("../unsee/build.sh");
const BUILD_PS1: &[u8] = include_bytes!("../unsee/build.ps1");

const SNAPSHOT_TRIES: u32 = 5;
/// Exit code of viberdb-unsee when the key does not open the database.
const WRONG_KEY: i32 = 3;

/// The form of a decrypted copy as this program makes it, besides the unsee source: raise it when what
/// viberdb itself does to the copy changes (indexes and the like), so that older copies are made again.
const COPY_FORMAT: i64 = 2;

fn sha256_hex(data: &[u8]) -> String {
    keys::hex(&Sha256::digest(data))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut f = File::open(path).at(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(keys::hex(&h.finalize()))
}

/// A directory name for unsee built for this Viber: the path with its separators (and the drive
/// colon on Windows) replaced, so that it stays one name.
fn bin_tag(viber_dir: &Path) -> String {
    let tag = show(viber_dir).trim_matches(['/', '\\']).replace(['/', '\\', ':'], "_");
    if tag.is_empty() { "root".into() } else { tag }
}

/// The sha256 of the unsee source this program carries: an unsee build is used only when it was built from it.
pub fn source_sha() -> String {
    sha256_hex(SRC)
}

/// Whether the file next to `exe` (`<exe>.source-sha256`) names the unsee source of this program.
fn built_from_this_source(exe: &Path) -> bool {
    exe.is_file() && fs::read_to_string(source_mark(exe)).is_ok_and(|s| s.trim() == source_sha())
}

/// viberdb-unsee built here from the embedded unsee/ sources (needs g++ and Qt 6 headers).
pub fn build(viber_dir: &Path) -> Result<PathBuf> {
    let exe = local_unsee(viber_dir);
    let src = tempfile::Builder::new().prefix("viberdb-build-").tempdir()?;
    fs::write(src.path().join("unsee.cpp"), SRC)?;
    let mut cmd = if cfg!(windows) {
        fs::write(src.path().join("build.ps1"), BUILD_PS1)?;
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(src.path().join("build.ps1"));
        c
    } else {
        fs::write(src.path().join("build.sh"), BUILD_SH)?;
        let mut c = Command::new("bash");
        c.arg(src.path().join("build.sh"));
        c
    };
    let r =
        cmd.arg(viber_dir).arg(&exe).output().map_err(|e| Error::Msg(format!("cannot build viberdb-unsee: {e}")))?;
    if !r.status.success() {
        let err = if r.stderr.is_empty() { &r.stdout } else { &r.stderr };
        return fail(format!("cannot build viberdb-unsee:\n{}", String::from_utf8_lossy(err).trim()));
    }
    fs::write(source_mark(&exe), sha256_hex(SRC))?;
    Ok(exe)
}

/// Next to a local build: the sha256 of the source it was built from.
fn source_mark(exe: &Path) -> PathBuf {
    exe.with_extension("source-sha256")
}

/// Where an unsee build built here for this Viber goes.
fn local_unsee(viber_dir: &Path) -> PathBuf {
    paths::cache().join("bin").join(bin_tag(viber_dir)).join(format!("viberdb-unsee{}", platform::EXE))
}

pub fn unsee(viber_dir: &Path, rebuild: bool) -> Result<PathBuf> {
    if rebuild {
        return build(viber_dir);
    }
    let local = local_unsee(viber_dir);
    if built_from_this_source(&local) {
        return Ok(local);
    }
    let installed = bundle::installed_unsee();
    if built_from_this_source(&installed) {
        return Ok(installed);
    }
    let cache = paths::cache();
    prune_unsee(&cache);
    if let Some(exe) = bundle::extract_unsee(&cache, &source_sha())? {
        return Ok(exe);
    }
    crate::note!("viberdb: no viberdb-unsee of this source for this platform: building it here");
    build(viber_dir)
}

/// Removes from the cache the bundled unsee builds of other sources (left by other versions of viberdb; one
/// that still runs extracts its own again) and the downloaded unsee builds of earlier versions (`prebuilt/`
/// before 0.6.0, `release/` in 0.6.0) and builds under the old name `viber_see` (before 0.6.1). Builds
/// made here are kept: they are rebuilt in place.
fn prune_unsee(cache: &Path) {
    let bin = cache.join("bin");
    for old in ["prebuilt", "release"] {
        let _ = fs::remove_dir_all(bin.join(old));
    }
    for dir in fs::read_dir(&bin).into_iter().flatten().flatten().map(|e| e.path()) {
        for old in ["viber_see", "viber_see.exe", "viber_see.source-sha256"] {
            let _ = fs::remove_file(dir.join(old));
        }
    }
    let Ok(dirs) = fs::read_dir(bin.join("bundled")) else { return };
    for dir in dirs.flatten().map(|e| e.path()) {
        let exe = dir.join(format!("viberdb-unsee{}", platform::EXE));
        if dir.is_dir() && !built_from_this_source(&exe) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

/// Where unsee would come from, without downloading or building anything (for `info`).
pub fn unsee_source(viber_dir: &Path) -> &'static str {
    if built_from_this_source(&local_unsee(viber_dir)) {
        "local build"
    } else if built_from_this_source(&bundle::installed_unsee()) {
        "installed"
    } else if !bundle::UNSEE.is_empty() {
        "bundled"
    } else {
        "a local build (none bundled in this binary)"
    }
}

pub fn run_unsee(exe: &Path, viber_dir: &Path, args: &[&Path], hexkey: &str) -> Result<Output> {
    let mut cmd = Command::new(exe);
    cmd.args(args).env("VIBER_HEXKEY", hexkey);
    platform::helper_env(&mut cmd, viber_dir);
    // SAFETY: umask is async-signal-safe; the plain copy unsee writes is owner-only from its first byte.
    // (On Windows the files under the user's profile are private through its ACL.)
    #[cfg(unix)]
    unsafe {
        cmd.pre_exec(|| {
            libc::umask(0o077);
            Ok(())
        });
    }
    cmd.output().map_err(|e| Error::Msg(format!("cannot run {}: {e}", exe.display())))
}

/// Size and mtime (ns) of viber.db and its WAL; the WAL is reused after a checkpoint and often keeps its size.
pub fn source_state(db_path: &Path) -> Value {
    let mut st = Map::new();
    for suffix in ["", "-wal"] {
        if let Ok(m) = fs::metadata(with_suffix(db_path, suffix)) {
            let ns = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
            let ns = ns.map(|d| d.as_nanos() as i64).unwrap_or(0);
            let key = if suffix.is_empty() { "db" } else { suffix };
            st.insert(key.into(), json!([m.len(), ns]));
        }
    }
    Value::Object(st)
}

fn with_suffix(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// true when viber.db and its -wal were copied; false when the -wal vanished meanwhile.
fn copy_db_files(db_path: &Path, dest_dir: &Path) -> Result<bool> {
    // -shm is not copied: SQLite rebuilds it from the WAL when the copy is opened
    for suffix in ["", "-wal"] {
        let p = with_suffix(db_path, suffix);
        let target = dest_dir.join(format!("viber.db{suffix}"));
        if target.symlink_metadata().is_ok() {
            fs::remove_file(&target)?; // left by an earlier attempt
        }
        if !suffix.is_empty() && !p.exists() {
            continue;
        }
        match fs::copy(&p, &target) {
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound && !suffix.is_empty() => return Ok(false),
            Err(e) => return Err(e).at(&p),
        }
    }
    Ok(true)
}

/// Copy viber.db with its -wal: the live database of a running Viber is never opened.
/// The files are copied one by one, so the copy is repeated when Viber changed them meanwhile
/// (a checkpoint between the copies would lose data). Returns (copy, source_state of what was copied).
pub fn snapshot(db_path: &Path, dest_dir: &Path) -> Result<(PathBuf, Value)> {
    snapshot_with(db_path, dest_dir, source_state, sleep)
}

pub fn snapshot_with(
    db_path: &Path,
    dest_dir: &Path,
    mut state: impl FnMut(&Path) -> Value,
    mut pause: impl FnMut(Duration),
) -> Result<(PathBuf, Value)> {
    for attempt in 0..SNAPSHOT_TRIES {
        let before = state(db_path);
        if copy_db_files(db_path, dest_dir)? && state(db_path) == before {
            return Ok((dest_dir.join("viber.db"), before));
        }
        pause(Duration::from_millis(200 * (attempt as u64 + 1)));
    }
    fail(format!("{} kept changing while it was copied; try again", db_path.display()))
}

/// Makes `part` the plain copy of `snap` with the first key candidate that opens it: one unsee run per
/// candidate (exit code 3 = wrong key, the next one is tried); returns the scheme of the key.
/// unsee removes the encryption of the snapshot in place (`decrypt`: SEE rewrites the pages, the copy is
/// the same database page by page), which is then moved to `part`; when the driver cannot do that, the
/// tables are copied into `part` (`export`).
fn plain_copy_with_key(
    exe: &Path,
    viber_dir: &Path,
    snap: &Path,
    part: &Path,
    profile: &Profile,
    account: &Account,
    explicit: Option<&str>,
) -> Result<&'static str> {
    let users = [profile.owner(), env::var("USER").unwrap_or_default()];
    let ts = account.timestamp_text();
    let mut tried = Vec::new();
    for (scheme, k) in keys::candidates(&profile.machine_id(), ts.as_deref(), &users, explicit) {
        let r = run_unsee(exe, viber_dir, &[Path::new("decrypt"), snap], &k)?;
        if r.status.success() {
            move_file(snap, part)?;
            return Ok(scheme);
        }
        if r.status.code() == Some(WRONG_KEY) {
            tried.push(scheme);
            continue;
        }
        crate::note!("viberdb: {} (copying the tables instead)", output_text(&r));
        let r = run_unsee(exe, viber_dir, &[Path::new("export"), snap, part], &k)?;
        if r.status.success() {
            return Ok(scheme);
        }
        return fail(format!("export failed: {}", output_text(&r)));
    }
    let mut hint = String::new();
    if !profile.is_copy() && !profile.machine_id_given() && !profile.is_default_location() {
        hint = format!(
            "\nFor a profile copied from another machine put the machine id of that machine ({}) into \
             {}/machine-id or pass --machine-id.",
            platform::MACHINE_ID_SOURCE,
            profile.path.display()
        );
    }
    let tried = if tried.is_empty() { "nothing".to_string() } else { tried.join(", ") };
    fail(format!("no key opened {} (tried: {tried}){hint}", account.db.display()))
}

/// What a failed unsee run said.
fn output_text(r: &Output) -> String {
    let err = if r.stderr.is_empty() { &r.stdout } else { &r.stderr };
    String::from_utf8_lossy(err).trim().to_string()
}

/// Moves `from` over `to`: a rename within the cache, a copy into another file system (`decrypt -o`).
fn move_file(from: &Path, to: &Path) -> Result<()> {
    // owner-only before it leaves the private cache (a copy takes the mode of its source)
    paths::chmod(from, 0o600).at(from)?;
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to).at(to)?;
    Ok(())
}

/// The cache holds decrypted histories: owner only, whichever command created it first.
pub fn private_cache(cache: &Path) -> Result<()> {
    paths::create_private_dir(cache).at(cache)
}

/// Metadata of a cached copy; None when it is absent or damaged (then the copy is made again).
fn load_meta(path: &Path) -> Option<Map<String, Value>> {
    let text = fs::read_to_string(path).ok()?;
    match serde_json::from_str(&text).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

fn remove_db(path: &Path) {
    for p in [path.to_path_buf(), with_suffix(path, "-journal")] {
        if p.symlink_metadata().is_ok() {
            let _ = fs::remove_file(p);
        }
    }
}

fn add_indexes(path: &Path) -> Result<()> {
    let con = rusqlite::Connection::open(path)?;
    let _ = con.execute("create index if not exists vdb_events_chat on Events(ChatID, TimeStamp)", []);
    // lookups by EventID: the copy keeps the original schema, where it is the rowid (INTEGER PRIMARY KEY)
    // and needs no index; a copy with plain columns (older exporter) gets one
    for (table, index) in [("Events", "vdb_events_id"), ("Messages", "vdb_messages_id")] {
        if !is_rowid_key(&con, table, "EventID") {
            let _ = con.execute(&format!("create index if not exists {index} on {table}(EventID)"), []);
        }
    }
    Ok(())
}

/// Whether `column` is the INTEGER PRIMARY KEY (an alias of the rowid) of `table`.
fn is_rowid_key(con: &rusqlite::Connection, table: &str, column: &str) -> bool {
    let Ok(mut st) = con.prepare(&format!("pragma table_info({table})")) else { return false };
    let cols: Vec<(String, String, i64)> = st
        .query_map([], |r| Ok((r.get(1)?, r.get::<_, String>(2)?, r.get(5)?)))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default();
    let keys: Vec<&(String, String, i64)> = cols.iter().filter(|c| c.2 > 0).collect();
    keys.len() == 1 && keys[0].0 == column && keys[0].1.eq_ignore_ascii_case("integer")
}

pub struct Decrypted {
    pub path: PathBuf,
    pub meta: Map<String, Value>,
}

/// Plain copy of the account database. Without `out` a per-account cache is used and refreshed
/// only when viber.db or its WAL changed.
pub fn decrypt(
    profile: &Profile,
    account: &Account,
    out: Option<PathBuf>,
    viber_dir: &Path,
    explicit_key: Option<&str>,
    refresh: bool,
    max_age: u64,
) -> Result<Decrypted> {
    let job = Job { profile, account, viber_dir, explicit_key, max_age };
    decrypt_in(&paths::cache(), || unsee(viber_dir, false), &job, out, refresh)
}

#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub profile: &'a Profile,
    pub account: &'a Account,
    pub viber_dir: &'a Path,
    pub explicit_key: Option<&'a str>,
    /// seconds a cached copy is reused although viber.db changed since (0: only a current one)
    pub max_age: u64,
}

/// decrypt() with the cache directory and unsee given; tests pass a fake unsee.
pub fn decrypt_in(
    cache: &Path,
    exe: impl FnOnce() -> Result<PathBuf>,
    job: &Job<'_>,
    out: Option<PathBuf>,
    refresh: bool,
) -> Result<Decrypted> {
    let Job { profile, account, viber_dir, explicit_key, max_age } = *job;
    private_cache(cache)?;
    let mut lock = None;
    let (out, meta_path) = match out {
        Some(o) => (o, None),
        None => {
            let o = cache.join(format!("{}.db", account.id));
            let meta_path = with_suffix(&o, ".json");
            if !refresh && let Some(d) = cached_copy(&o, &meta_path, account, max_age) {
                return Ok(d);
            }
            // one export per account at a time; a run that waited takes the copy the other one made
            lock = Some(lock_account(cache, &account.id)?);
            if !refresh && let Some(d) = cached_copy(&o, &meta_path, account, max_age) {
                return Ok(d);
            }
            (o, Some(meta_path))
        }
    };
    let exe = exe()?;
    // a file of its own next to the result (0600 from the start), renamed over it when complete;
    // dropped (deleted) on any error, so a partial plain copy of the history does not stay on disk
    let dir = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let part = tempfile::Builder::new().prefix(".viberdb-").suffix(".part").tempfile_in(dir).at(dir)?.into_temp_path();
    let made = (|| -> Result<(Value, &'static str)> {
        // the snapshot goes into the private cache, not into $TMPDIR (often a tmpfs: the whole database in memory)
        let tmp = tempfile::Builder::new().prefix(".snapshot-").tempdir_in(cache)?;
        let (snap, state) = snapshot(&account.db, tmp.path())?;
        let scheme = plain_copy_with_key(&exe, viber_dir, &snap, &part, profile, account, explicit_key)?;
        add_indexes(&part)?;
        paths::chmod(&part, 0o600).at(&part)?;
        Ok((state, scheme))
    })();
    let journal = with_suffix(&part, "-journal");
    let (state, scheme) = match made {
        Ok(v) => v,
        Err(e) => {
            remove_db(&journal);
            return Err(e);
        }
    };
    persist(part, &out)?;
    remove_db(&journal);
    let mut meta = Map::new();
    meta.insert("source".into(), Value::from(show(&account.db)));
    meta.insert("account".into(), Value::from(account.id.clone()));
    meta.insert("state".into(), state);
    meta.insert("key_scheme".into(), Value::from(scheme));
    meta.insert("exporter".into(), Value::from(sha256_hex(SRC)));
    meta.insert("format".into(), Value::from(COPY_FORMAT));
    meta.insert("created".into(), Value::from(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()));
    meta.insert("created_unix".into(), Value::from(chrono::Utc::now().timestamp()));
    meta.insert("cached".into(), Value::Bool(false));
    if let Some(mp) = meta_path {
        fs::write(&mp, json_line(&Value::Object(meta.clone()))).at(&mp)?;
        paths::chmod(&mp, 0o600).at(&mp)?;
    }
    drop(lock);
    Ok(Decrypted { path: out, meta })
}

/// Renames the finished copy over `out`. On Windows a file cannot be replaced while another viberdb has it
/// open (watch, a long query): wait for it a while.
fn persist(mut part: tempfile::TempPath, out: &Path) -> Result<()> {
    for _ in 0..100 {
        match part.persist(out) {
            Ok(()) => return Ok(()),
            Err(e) if e.error.kind() == io::ErrorKind::PermissionDenied => {
                part = e.path;
                sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(e.error).at(out),
        }
    }
    part.persist(out).map_err(|e| e.error).at(out)
}

/// The cached copy of the account when it is current: same source, same state of viber.db and its WAL.
fn cached_copy(copy: &Path, meta_path: &Path, account: &Account, max_age: u64) -> Option<Decrypted> {
    if !copy.exists() {
        return None;
    }
    let mut meta = load_meta(meta_path)?;
    let same_source = meta.get("source").and_then(Value::as_str) == Some(&show(&account.db));
    // a copy made by another exporter (an older unsee or viberdb) is made again
    let same_exporter = meta.get("exporter").and_then(Value::as_str) == Some(&sha256_hex(SRC))
        && meta.get("format").and_then(Value::as_i64) == Some(COPY_FORMAT);
    if !same_source || !same_exporter {
        return None;
    }
    let current = meta.get("state") == Some(&source_state(&account.db));
    let young = || {
        let made = meta.get("created_unix").and_then(Value::as_i64)?;
        let age = chrono::Utc::now().timestamp().checked_sub(made)?;
        (0..=max_age as i64).contains(&age).then_some(())
    };
    if !current && (max_age == 0 || young().is_none()) {
        return None;
    }
    meta.insert("cached".into(), Value::Bool(true));
    if !current {
        meta.insert("outdated".into(), Value::Bool(true)); // Viber changed the database since
    }
    Some(Decrypted { path: copy.to_path_buf(), meta })
}

/// An exclusive lock on <cache>/<account>.lock, held while the returned file is open.
fn lock_account(cache: &Path, id: &str) -> Result<File> {
    let p = cache.join(format!("{id}.lock"));
    let f = File::options().create(true).truncate(false).write(true).open(&p).at(&p)?;
    f.lock().at(&p)?;
    Ok(f)
}

const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

fn is_sqlite(p: &Path) -> bool {
    let mut head = [0u8; 16];
    File::open(p).and_then(|mut f| f.read_exact(&mut head)).is_ok() && &head == SQLITE_MAGIC
}

/// Refuses an output file of `decrypt -o` inside the Viber profile (the encrypted viber.db is there),
/// a directory, and an existing file that is not an SQLite database (unless `force`).
pub fn check_output(profile: &Profile, out: &Path, force: bool) -> Result<()> {
    // the existing directory of the target resolved, the file name kept: symlinks and .. do not hide it
    let parent = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let real_dir = fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let real_profile = fs::canonicalize(&profile.path).unwrap_or_else(|_| profile.path.clone());
    if real_dir.starts_with(&real_profile) {
        return fail(format!(
            "{} is inside the Viber profile {}: viberdb never writes there; choose another file",
            out.display(),
            profile.path.display()
        ));
    }
    if out.is_dir() {
        return fail(format!("{} is a directory", out.display()));
    }
    if out.exists() && !force && !is_sqlite(out) {
        return fail(format!("{} exists and is not an SQLite database; pass --force to replace it", out.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsee_builds_of_other_sources_are_pruned() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("bin");
        let name = format!("viberdb-unsee{}", platform::EXE);
        let put = |dir: &Path, mark: &str| {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join(&name), b"x").unwrap();
            fs::write(source_mark(&dir.join(&name)), mark).unwrap();
        };
        put(&bin.join("bundled").join("new"), &source_sha());
        put(&bin.join("bundled").join("old"), "0000");
        put(&bin.join("release").join("old"), &source_sha());
        put(&bin.join("prebuilt").join("old"), "0000");
        put(&bin.join("opt_viber"), "0000");
        fs::write(bin.join("opt_viber").join("viber_see"), b"x").unwrap();
        prune_unsee(d.path());
        assert!(bin.join("bundled").join("new").is_dir());
        assert!(!bin.join("bundled").join("old").exists());
        assert!(!bin.join("release").exists());
        assert!(!bin.join("prebuilt").exists());
        assert!(bin.join("opt_viber").is_dir(), "a local build stays");
        assert!(!bin.join("opt_viber").join("viber_see").exists(), "the old name goes");
    }
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;

    fn write(p: &Path, s: &str) {
        fs::write(p, s).unwrap();
    }

    #[test]
    fn eventid_index_only_when_it_is_not_the_rowid() {
        let d = tempfile::tempdir().unwrap();
        let keyed = d.path().join("keyed.db");
        rusqlite::Connection::open(&keyed)
            .unwrap()
            .execute_batch(
                "create table Events(EventID integer primary key autoincrement, ChatID int, TimeStamp int);
                 create table Messages(EventID integer primary key, Body text);",
            )
            .unwrap();
        let plain = d.path().join("plain.db");
        rusqlite::Connection::open(&plain)
            .unwrap()
            .execute_batch("create table Events(EventID INT, ChatID INT, TimeStamp INT);")
            .unwrap();
        let names = |p: &Path| -> Vec<String> {
            add_indexes(p).unwrap();
            let c = rusqlite::Connection::open(p).unwrap();
            let mut st = c.prepare("select name from sqlite_master where name like 'vdb_%' order by 1").unwrap();
            st.query_map([], |r| r.get(0)).unwrap().flatten().collect()
        };
        assert_eq!(names(&keyed), ["vdb_events_chat"]);
        assert_eq!(names(&plain), ["vdb_events_chat", "vdb_events_id"]);
    }

    #[test]
    fn helper_dir_name_is_one_name() {
        assert_eq!(bin_tag(Path::new("/opt/viber")), "opt_viber");
        assert_eq!(bin_tag(Path::new(r"C:\Users\u\AppData\Local\Viber")), "C__Users_u_AppData_Local_Viber");
        assert_eq!(bin_tag(Path::new("/")), "root");
    }

    #[test]
    fn state_sees_changes_within_a_second() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("viber.db");
        write(&db, "db");
        let f = File::options().write(true).open(&db).unwrap();
        let t = std::time::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        f.set_modified(t).unwrap();
        let before = source_state(&db);
        f.set_modified(t + Duration::from_nanos(500)).unwrap();
        assert_ne!(source_state(&db), before);
    }

    #[test]
    fn copy_is_repeated_while_the_source_changes() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("viber.db");
        write(&db, "db");
        let snap_dir = d.path().join("snap");
        fs::create_dir(&snap_dir).unwrap();
        let mut states =
            vec![json!({"db": [1, 1]}), json!({"db": [1, 2]}), json!({"db": [1, 2]}), json!({"db": [1, 2]})]
                .into_iter();
        let (snap, state) = snapshot_with(&db, &snap_dir, |_| states.next().unwrap(), |_| {}).unwrap();
        assert_eq!((snap, state), (snap_dir.join("viber.db"), json!({"db": [1, 2]})));
    }

    #[test]
    fn gives_up_when_the_source_keeps_changing() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("viber.db");
        write(&db, "db");
        let mut n = 0;
        let r = snapshot_with(
            &db,
            d.path(),
            |_| {
                n += 1;
                json!({"db": [1, n]})
            },
            |_| {},
        );
        assert!(r.is_err());
    }

    #[test]
    fn wal_of_an_earlier_attempt_is_not_kept() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("viber.db");
        write(&db, "db");
        let snap_dir = d.path().join("snap");
        fs::create_dir(&snap_dir).unwrap();
        write(&snap_dir.join("viber.db-wal"), "stale");
        snapshot(&db, &snap_dir).unwrap();
        let names: Vec<_> = fs::read_dir(&snap_dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["viber.db"]);
    }

    #[cfg(unix)] // a shell script stands for unsee
    /// A profile with one account and a fake viberdb-unsee that "exports" a prepared plain database.
    struct Fake {
        dir: tempfile::TempDir,
        profile: Profile,
        account: Account,
    }

    #[cfg(unix)] // a shell script stands for unsee
    impl Fake {
        fn new() -> Fake {
            let dir = tempfile::tempdir().unwrap();
            let prof_dir = dir.path().join("profile");
            fs::create_dir_all(prof_dir.join("375000000001")).unwrap();
            let con = rusqlite::Connection::open(prof_dir.join("config.db")).unwrap();
            con.execute_batch(
                "create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);
                 insert into Accounts values ('375000000001', 'me', 1, 1);",
            )
            .unwrap();
            write(&prof_dir.join("375000000001").join("viber.db"), "encrypted");
            let plain = dir.path().join("prepared.db");
            rusqlite::Connection::open(&plain)
                .unwrap()
                .execute_batch("create table Events(EventID INT, ChatID INT, TimeStamp INT)")
                .unwrap();
            let script = format!(
                "#!/bin/sh\n[ -e '{wrong}' ] && exit 3\ncase \"$1\" in\n  check) exit 0 ;;\n  \
                 decrypt) [ -e '{norekey}' ] && {{ echo 'viberdb-unsee: rekey: not supported' >&2; exit 4; }}\n    \
                 echo x >> '{log}'; sleep 0.3; cp '{plain}' \"$2\"\n    \
                 if [ -e '{fail}' ]; then echo 'viberdb-unsee: rekey: disk full' >&2; exit 4; fi ;;\n  \
                 export) echo x >> '{log}'; sleep 0.3; cp '{plain}' \"$3\"\n    \
                 if [ -e '{fail}' ]; then echo 'viberdb-unsee: commit: disk full' >&2; exit 4; fi ;;\nesac\n",
                log = dir.path().join("exports.log").display(),
                plain = plain.display(),
                fail = dir.path().join("fail").display(),
                wrong = dir.path().join("wrongkey").display(),
                norekey = dir.path().join("norekey").display()
            );
            let exe = dir.path().join("viberdb-unsee");
            write(&exe, &script);
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
            let profile = Profile::new(Some(prof_dir.to_str().unwrap()), Some("0123"), None, None).unwrap();
            let account = profile.account(None).unwrap();
            Fake { dir, profile, account }
        }

        fn cache(&self) -> PathBuf {
            self.dir.path().join("cache").join("viberdb")
        }

        fn run(&self, out: Option<PathBuf>, refresh: bool) -> Result<Decrypted> {
            self.run_aged(out, refresh, 0)
        }

        fn run_aged(&self, out: Option<PathBuf>, refresh: bool, max_age: u64) -> Result<Decrypted> {
            let job = Job {
                profile: &self.profile,
                account: &self.account,
                viber_dir: self.dir.path(),
                explicit_key: Some("ff"),
                max_age,
            };
            decrypt_in(&self.cache(), || Ok(self.dir.path().join("viberdb-unsee")), &job, out, refresh)
        }

        fn exports(&self) -> usize {
            fs::read_to_string(self.dir.path().join("exports.log")).map(|s| s.lines().count()).unwrap_or(0)
        }
    }

    #[cfg(unix)] // a shell script stands for unsee
    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    #[cfg(unix)] // a shell script stands for unsee
    fn tables_are_copied_when_the_driver_cannot_rekey() {
        let f = Fake::new();
        write(&f.dir.path().join("norekey"), "");
        let d = f.run(None, false).unwrap();
        assert_eq!(d.meta["cached"], json!(false));
        assert_eq!(f.exports(), 1, "only the export ran to the end");
        assert!(rusqlite::Connection::open(&d.path).unwrap().prepare("select * from Events").is_ok());
    }

    #[test]
    #[cfg(unix)] // a shell script stands for unsee
    fn a_wrong_key_is_reported_and_leaves_nothing() {
        let f = Fake::new();
        write(&f.dir.path().join("wrongkey"), "");
        let err = f.run(None, false).err().unwrap().to_string();
        assert!(err.contains("no key opened"), "{err}");
        let left: Vec<_> = fs::read_dir(f.cache()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert!(left.iter().all(|n| !n.to_string_lossy().ends_with(".part")), "{left:?}");
    }

    #[cfg(unix)] // a shell script stands for unsee
    #[test]
    fn failed_export_leaves_no_plain_data() {
        let f = Fake::new();
        write(&f.dir.path().join("fail"), "");
        let out_dir = f.dir.path().join("out");
        fs::create_dir(&out_dir).unwrap();
        let err = f.run(Some(out_dir.join("plain.db")), true).err().unwrap();
        assert!(err.to_string().contains("disk full"), "{err}");
        assert_eq!(fs::read_dir(&out_dir).unwrap().count(), 0);
    }

    #[cfg(unix)] // a shell script stands for unsee
    #[test]
    fn cache_is_private_even_if_created_by_another_command() {
        let f = Fake::new();
        fs::create_dir_all(f.cache()).unwrap();
        fs::set_permissions(f.cache(), fs::Permissions::from_mode(0o755)).unwrap();
        let d = f.run(None, false).unwrap();
        assert_eq!((mode(&f.cache()), mode(&d.path), d.meta["cached"].clone()), (0o700, 0o600, json!(false)));
        assert_eq!(d.meta["key_scheme"], json!("explicit"));
    }

    #[test]
    #[cfg(unix)] // a shell script stands for unsee
    fn a_young_copy_is_reused_with_max_age() {
        let f = Fake::new();
        f.run(None, false).unwrap();
        // Viber wrote to the database meanwhile
        write(&f.account.db, "encrypted, changed");
        let d = f.run_aged(None, false, 60).unwrap();
        assert_eq!((d.meta["cached"].clone(), d.meta["outdated"].clone()), (json!(true), json!(true)));
        assert_eq!(f.exports(), 1);
        // without max-age, or older than it, the copy is made again
        assert_eq!(f.run(None, false).unwrap().meta["cached"], json!(false));
        write(&f.account.db, "encrypted, changed again");
        let meta_path = f.cache().join("375000000001.db.json");
        let mut meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
        meta["created_unix"] = json!(chrono::Utc::now().timestamp() - 120);
        fs::write(&meta_path, meta.to_string()).unwrap();
        assert_eq!(f.run_aged(None, false, 60).unwrap().meta["cached"], json!(false));
        // --refresh wins
        assert_eq!(f.run_aged(None, true, 60).unwrap().meta["cached"], json!(false));
        assert_eq!(f.exports(), 4);
    }

    #[cfg(unix)] // a shell script stands for unsee
    #[test]
    fn cache_is_reused_and_a_damaged_meta_is_redone() {
        let f = Fake::new();
        f.run(None, false).unwrap();
        assert_eq!(f.run(None, false).unwrap().meta["cached"], json!(true));
        write(&f.cache().join("375000000001.db.json"), "{broken");
        assert_eq!(f.run(None, false).unwrap().meta["cached"], json!(false));
        assert_eq!(f.exports(), 2);
        // a copy made by another exporter (older metadata without it, or another unsee source) is redone
        let meta_path = f.cache().join("375000000001.db.json");
        let mut meta: Value = serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
        meta["exporter"] = json!("an older unsee");
        fs::write(&meta_path, meta.to_string()).unwrap();
        assert_eq!(f.run(None, false).unwrap().meta["cached"], json!(false));
        assert_eq!(f.exports(), 3);
        assert_eq!(f.run(None, false).unwrap().meta["cached"], json!(true));
    }

    #[cfg(unix)] // a shell script stands for unsee
    #[test]
    fn parallel_runs_share_one_export() {
        let f = Fake::new();
        let results: Vec<Result<Decrypted>> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..3).map(|_| s.spawn(|| f.run(None, false))).collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        assert!(
            results.iter().all(Result::is_ok),
            "{:?}",
            results.iter().filter_map(|r| r.as_ref().err()).collect::<Vec<_>>()
        );
        assert_eq!(f.exports(), 1, "the runs that waited took the fresh copy");
        let leftovers: Vec<_> = fs::read_dir(f.cache()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert!(leftovers.iter().all(|n| !n.to_string_lossy().ends_with(".part")), "{leftovers:?}");
    }

    #[test]
    fn output_never_inside_the_profile_nor_over_other_files() {
        let d = tempfile::tempdir().unwrap();
        let prof_dir = d.path().join("profile");
        fs::create_dir_all(prof_dir.join("375000000001")).unwrap();
        rusqlite::Connection::open(prof_dir.join("config.db"))
            .unwrap()
            .execute_batch("create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT)")
            .unwrap();
        let profile = Profile::new(Some(prof_dir.to_str().unwrap()), Some("0"), None, None).unwrap();
        let inside = prof_dir.join("375000000001").join("viber.db");
        write(&inside, "encrypted");
        assert!(check_output(&profile, &inside, true).unwrap_err().to_string().contains("inside the Viber profile"));
        let sneaky = d.path().join("elsewhere").join("..").join("profile").join("plain.db");
        fs::create_dir(d.path().join("elsewhere")).unwrap();
        assert!(check_output(&profile, &sneaky, true).is_err(), ".. does not hide the profile");
        let notes = d.path().join("notes.txt");
        write(&notes, "my notes");
        assert!(check_output(&profile, &notes, false).unwrap_err().to_string().contains("--force"));
        assert!(check_output(&profile, &notes, true).is_ok());
        let old_copy = d.path().join("old.db");
        rusqlite::Connection::open(&old_copy).unwrap().execute_batch("create table t(a)").unwrap();
        assert!(check_output(&profile, &old_copy, false).is_ok(), "an earlier copy is replaced");
        assert!(check_output(&profile, &d.path().join("new.db"), false).is_ok());
        assert!(check_output(&profile, d.path(), true).is_err(), "a directory");
    }

    #[cfg(unix)] // a shell script stands for unsee
    #[test]
    fn files_of_the_helper_are_private() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("plain.db");
        let script = d.path().join("unsee.sh");
        write(&script, "#!/bin/sh\necho \"$VIBER_HEXKEY\" > \"$1\"\n");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let r = run_unsee(&script, d.path(), &[&out], "ff").unwrap();
        assert!(r.status.success());
        assert_eq!(fs::read_to_string(&out).unwrap(), "ff\n");
        assert_eq!(fs::metadata(&out).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
