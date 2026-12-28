//! The binary installs, upgrades and removes itself; it also runs without installation.

pub mod agents;
pub mod browser;
pub mod bundle;
pub mod files;
pub mod net;
pub mod service;
pub mod shortcut;
pub mod update;
pub mod user_path;

use std::env;
use std::fs::{self};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, abspath, expand_user};
use crate::base::platform::home;

pub const REPO: &str = "mbutov/viberdb";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// --dir, else $XDG_BIN_HOME, else ~/.local/bin (on Windows %LOCALAPPDATA%\Programs\viberdb).
pub fn bin_dir(dir: Option<&str>) -> PathBuf {
    match dir.filter(|d| !d.is_empty()) {
        Some(d) => abspath(expand_user(d)),
        None => match env::var("XDG_BIN_HOME").ok().filter(|d| !d.is_empty()) {
            Some(d) => PathBuf::from(d),
            None if cfg!(windows) => crate::base::platform::cache_base().join("Programs").join("viberdb"),
            None => home().join(".local").join("bin"),
        },
    }
}

/// The file name of the command: viberdb, viberdb.exe.
fn command_name() -> String {
    format!("viberdb{}", crate::base::platform::EXE)
}

/// Whether `dir` is one of the directories in $PATH.
pub fn in_path(dir: &Path) -> bool {
    let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    env::var_os("PATH").is_some_and(|p| env::split_paths(&p).any(|d| fs::canonicalize(&d).unwrap_or(d) == dir))
}

/// The running binary, symlinks resolved: the file to replace on upgrade.
pub fn current_exe() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    Ok(fs::canonicalize(&exe).map(|p| paths::plain_windows_path(&p)).unwrap_or(exe))
}

/// Writes `src` over `target` through a temporary file next to it, so the target is never half written.
fn replace_with(src: &Path, target: &Path) -> Result<()> {
    let dir = target.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(dir).at(dir)?;
    let part = dir.join(".viberdb.part");
    fs::copy(src, &part).at(src)?;
    paths::chmod(&part, 0o755).at(&part)?;
    let old = target.with_extension("exe.old");
    let moved = cfg!(windows) && target.exists();
    if moved {
        // a running .exe cannot be overwritten on Windows, but it can be renamed out of the way
        let _ = fs::remove_file(&old);
        fs::rename(target, &old).at(target)?;
    }
    if let Err(e) = fs::rename(&part, target) {
        if moved {
            let _ = fs::rename(&old, target); // the command stays as it was
        }
        let _ = fs::remove_file(&part);
        return Err(e).at(target);
    }
    Ok(())
}

/// Deletes the command; on Windows the running .exe cannot be deleted: it is moved aside and deleted by a
/// short-lived cmd after this process has ended.
fn remove_command(target: &Path) -> Result<()> {
    match fs::remove_file(target) {
        Ok(()) => Ok(()),
        Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {
            let old = target.with_extension("exe.old");
            let _ = fs::remove_file(&old);
            fs::rename(target, &old).at(target)?;
            delete_after_exit(&old);
            Ok(())
        }
        Err(e) => Err(e).at(target),
    }
}

#[cfg(windows)]
fn delete_after_exit(p: &Path) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // ping waits about two seconds, long enough for this process to end; then the directory goes too
    // when nothing else is left in it (rmdir removes only an empty one)
    let dir = p.parent().map(|d| d.display().to_string()).unwrap_or_default();
    let script = format!("/c ping -n 3 127.0.0.1 >nul & del /f /q \"{}\" & rmdir \"{dir}\" 2>nul", p.display());
    let _ =
        std::process::Command::new("cmd").raw_arg(script).creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW).spawn();
}

#[cfg(not(windows))]
fn delete_after_exit(_: &Path) {}

/// Removes the viberdb.exe.old an upgrade or uninstall on Windows left next to the running command.
pub fn remove_stale_old() {
    if cfg!(windows)
        && let Ok(exe) = current_exe()
    {
        let _ = fs::remove_file(exe.with_extension("exe.old"));
    }
}

pub struct Installed {
    pub path: PathBuf,
    /// The running binary is already the installed one.
    pub already: bool,
}

/// Copies the binary `exe` into `dir` as `viberdb`.
pub fn install(exe: &Path, dir: &Path) -> Result<Installed> {
    let target = dir.join(command_name());
    if fs::canonicalize(&target).ok().map(|p| paths::plain_windows_path(&p)).as_deref() == Some(exe) {
        return Ok(Installed { path: target, already: true });
    }
    if target.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return fail(format!("{} is a directory", target.display()));
    }
    replace_with(exe, &target)?;
    Ok(Installed { path: target, already: false })
}

/// The release asset with the binary for this machine.
pub fn asset_name() -> Option<String> {
    crate::base::platform::TARGET.map(|t| format!("viberdb-{t}{}", crate::base::platform::EXE))
}

/// The numbers of a release tag: "0.4.0" (an old "v0.3.0" too); None for other tags such as helper-2.
fn parse_version(tag: &str) -> Option<Vec<u64>> {
    let nums: Option<Vec<u64>> = tag.strip_prefix('v').unwrap_or(tag).split('.').map(|p| p.parse().ok()).collect();
    nums.filter(|n| !n.is_empty())
}

/// The version of a release tag as printed by `--version`: "0.4.0".
fn plain_version(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

/// The release tag to install: the one of `wanted` (with or without "v"), else the newest;
/// only published releases (not drafts or prereleases) with `asset` count.
pub fn pick_tag(releases: &Value, asset: &str, wanted: Option<&str>) -> Option<String> {
    let wanted = wanted.map(parse_version);
    releases
        .as_array()?
        .iter()
        .filter(|r| r["draft"] != Value::Bool(true) && r["prerelease"] != Value::Bool(true))
        .filter(|r| r["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == asset)))
        .filter_map(|r| r["tag_name"].as_str())
        .filter_map(|t| parse_version(t).map(|v| (v, t.to_string())))
        .filter(|(v, _)| wanted.as_ref().is_none_or(|w| w.as_ref() == Some(v)))
        .max()
        .map(|(_, t)| t)
}

/// The sha256 of `name` in a SHA256SUMS file ("<hash>  <name>" lines).
pub fn sum_of(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|l| {
        let (hash, file) = l.split_once(char::is_whitespace)?;
        (file.trim_start().trim_start_matches('*') == name).then(|| hash.to_lowercase())
    })
}

/// SHA256SUMS of the release `tag` when it lists `asset`.
fn sums_with(tag: &str, asset: &str) -> Option<String> {
    let sums = net::text(&format!("https://github.com/{REPO}/releases/download/{tag}/SHA256SUMS")).ok()?;
    sum_of(&sums, asset).map(|_| sums)
}

/// The tag in a releases/tag/<tag> address.
fn tag_of_url(url: &str) -> Option<&str> {
    url.rsplit_once("/releases/tag/").map(|(_, t)| t).filter(|t| !t.is_empty() && !t.contains('/'))
}

/// The release to install with its SHA256SUMS: `wanted` (tag with or without "v"), else the newest.
/// The newest is found through the redirect of releases/latest and the files of the release, without the
/// GitHub API (60 requests an hour without a token); the API is asked only when the latest release has no
/// binary for this platform.
fn find_release(asset: &str, wanted: Option<&str>) -> Result<Option<(String, String)>> {
    if let Some(w) = wanted {
        let w = plain_version(w);
        return Ok([w.to_string(), format!("v{w}")].into_iter().find_map(|t| sums_with(&t, asset).map(|s| (t, s))));
    }
    let latest = net::final_url(&format!("https://github.com/{REPO}/releases/latest")).ok();
    if let Some(tag) = latest.as_deref().and_then(tag_of_url)
        && let Some(sums) = sums_with(tag, asset)
    {
        return Ok(Some((tag.to_string(), sums)));
    }
    let releases: Value =
        serde_json::from_str(&net::text(&format!("https://api.github.com/repos/{REPO}/releases?per_page=100"))?)?;
    Ok(pick_tag(&releases, asset, None).and_then(|t| sums_with(&t, asset).map(|s| (t, s))))
}

pub struct Upgraded {
    pub path: PathBuf,
    pub from: String,
    pub to: String,
    pub changed: bool,
}

/// Replaces the binary `exe` with the release `version` (default: the newest), checked by sha256.
/// Whether this viberdb runs from an npm package (the launcher sets `VIBERDB_NPM`, the binary lies in
/// `node_modules`): npm, not viberdb, replaces it (spec 019 FR-007).
pub fn from_npm(exe: &Path) -> bool {
    std::env::var_os(NPM_VAR).is_some_and(|v| v == "1") || exe.components().any(|c| c.as_os_str() == "node_modules")
}

/// What the npm launcher sets.
pub const NPM_VAR: &str = "VIBERDB_NPM";

/// How a viberdb from npm is updated.
pub const NPM_UPDATE: &str = "npx viberdb@latest, or npm update -g viberdb";

pub fn upgrade(exe: &Path, version: Option<&str>, force: bool) -> Result<Upgraded> {
    if from_npm(exe) {
        return fail(format!("this viberdb comes from an npm package: update it with npm ({NPM_UPDATE})"));
    }
    let Some(asset) = asset_name() else {
        return fail(format!(
            "no release binary for this machine; build it: cargo install --force --git https://github.com/{REPO}"
        ));
    };
    let wanted = version.filter(|v| !v.is_empty());
    let Some((tag, sums)) = find_release(&asset, wanted)? else {
        return fail(match wanted {
            Some(w) => format!("no viberdb release {w} with {asset}"),
            None => format!("no viberdb release with {asset} found"),
        });
    };
    let to = plain_version(&tag).to_string();
    let up = |changed| Upgraded { path: exe.to_path_buf(), from: VERSION.into(), to: to.clone(), changed };
    let newer = parse_version(&tag) > parse_version(VERSION);
    if !force && (to == VERSION || (wanted.is_none() && !newer)) {
        return Ok(up(false));
    }
    let base = format!("https://github.com/{REPO}/releases/download/{tag}");
    let Some(want) = sum_of(&sums, &asset) else {
        return fail(format!("no {asset} in SHA256SUMS of {tag}"));
    };
    let tmp = tempfile::Builder::new().prefix("viberdb-upgrade-").tempdir()?;
    let file = tmp.path().join(&asset);
    net::download(&format!("{base}/{asset}"), &file)?;
    if crate::base::hash::sha256_file(&file)? != want {
        return fail(format!("{asset} of {tag} has a wrong sha256; nothing changed"));
    }
    replace_with(&file, exe)?;
    Ok(up(true))
}

/// Removes the installed binary in `dir` and, unless kept, the cache; returns what was removed.
pub fn uninstall(dir: &Path, cache: &Path, keep_cache: bool) -> Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    // the cache first: it holds the decrypted history, and removing the command may need a detour
    if !keep_cache && cache.exists() {
        fs::remove_dir_all(cache).at(cache)?;
        removed.push(cache.to_path_buf());
    }
    let target = dir.join(command_name());
    if target.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
        remove_command(&target)?;
        removed.insert(0, target.clone());
    }
    let _ = fs::remove_file(target.with_extension("exe.old"));
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn release_tags() {
        let releases = json!([
            {"tag_name": "helper-3", "draft": false, "prerelease": false, "assets": [{"name": "viber_see-linux-x86_64"}]},
            {"tag_name": "0.10.0", "draft": false, "prerelease": true, "assets": [{"name": "viberdb-linux-x86_64"}]},
            {"tag_name": "0.9.1", "draft": false, "prerelease": false, "assets": [{"name": "viberdb-linux-x86_64"}]},
            {"tag_name": "0.10.1", "draft": false, "prerelease": false, "assets": []},
            {"tag_name": "v0.3.0", "draft": false, "prerelease": false, "assets": [{"name": "viberdb-linux-x86_64"}]}
        ]);
        let pick = |w| pick_tag(&releases, "viberdb-linux-x86_64", w);
        assert_eq!(pick(None).as_deref(), Some("0.9.1"));
        assert_eq!(pick(Some("0.3.0")).as_deref(), Some("v0.3.0"));
        assert_eq!(pick(Some("v0.9.1")).as_deref(), Some("0.9.1"));
        assert_eq!(pick(Some("0.10.1")), None);
        assert_eq!(pick(Some("helper-3")), None);
        assert_eq!(pick_tag(&json!([]), "viberdb-linux-x86_64", None), None);
    }

    #[test]
    fn tag_from_the_latest_redirect() {
        let url = |t: &str| format!("https://github.com/{REPO}/releases/tag/{t}");
        assert_eq!(tag_of_url(&url("0.6.0")), Some("0.6.0"));
        assert_eq!(tag_of_url(&format!("https://github.com/{REPO}/releases")), None);
        assert_eq!(tag_of_url(&url("")), None);
    }

    #[test]
    fn sha256sums_lines() {
        let sums = "ABC123  viberdb-linux-x86_64\ndef456 *other\n";
        assert_eq!(sum_of(sums, "viberdb-linux-x86_64").as_deref(), Some("abc123"));
        assert_eq!(sum_of(sums, "other").as_deref(), Some("def456"));
        assert_eq!(sum_of(sums, "missing"), None);
        // the release lists the helper source with its path
        let release = "aa  viberdb-linux-x86_64\nbb  viber_see-linux-x86_64\ncc  helper/viber_see.cpp\n";
        assert_eq!(sum_of(release, "helper/viber_see.cpp").as_deref(), Some("cc"));
    }

    #[test]
    fn install_copies_and_uninstall_removes() {
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("downloaded");
        fs::write(&exe, "binary").unwrap();
        let bin = d.path().join("bin");
        let got = install(&exe, &bin).unwrap();
        assert!(!got.already);
        let installed = bin.join(command_name());
        assert_eq!(fs::read_to_string(&installed).unwrap(), "binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&installed).unwrap().permissions().mode() & 0o777, 0o755);
        }
        // installing the installed binary again changes nothing
        let again = install(&paths::plain_windows_path(&fs::canonicalize(&installed).unwrap()), &bin).unwrap();
        assert!(again.already);

        let cache = d.path().join("cache");
        fs::create_dir_all(cache.join("bin")).unwrap();
        assert_eq!(uninstall(&bin, &cache, true).unwrap(), std::slice::from_ref(&installed));
        assert!(cache.exists());
        assert_eq!(uninstall(&bin, &cache, false).unwrap(), std::slice::from_ref(&cache));
        assert!(!cache.exists());
    }

    #[test]
    fn a_binary_from_npm_is_known_by_its_path() {
        let p = std::path::Path::new("/home/me/.npm/_npx/1/node_modules/@viberdb/linux-x64/bin/viberdb");
        assert!(from_npm(p));
        assert_eq!(
            from_npm(std::path::Path::new("/home/me/.local/bin/viberdb")),
            std::env::var_os(NPM_VAR).is_some_and(|v| v == "1")
        );
    }

    #[test]
    fn bin_dir_from_option() {
        let (given, want) =
            if cfg!(windows) { (r"C:\opt\x\..\bin", r"C:\opt\bin") } else { ("/opt/x/../bin", "/opt/bin") };
        assert_eq!(bin_dir(Some(given)), PathBuf::from(want));
    }
}
