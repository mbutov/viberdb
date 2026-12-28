//! The background check for a new release (spec 017). A command whose check is due starts
//! `viberdb __check-update` as a detached process and goes on; that process asks GitHub what `upgrade`
//! asks (the redirect of releases/latest) and writes the answer into `<cache>/update.json`. The next
//! commands print one line on stderr while the binary is older than the release it saw.

use std::fs::{self, File};
use std::path::PathBuf;
use std::time::Duration;

use serde_json::{Value, json};

use super::{REPO, VERSION, net, parse_version, plain_version, tag_of_url};
use crate::base::config::Config;
use crate::base::error::{IoContext, Result};
use crate::base::paths;

/// Turns the check off whatever the config says (tests, CI, the agent's environment).
pub const OFF_VAR: &str = "VIBERDB_NO_UPDATE_CHECK";
/// A check that failed (no network) is tried again after this long, not on every command.
const RETRY_SECONDS: i64 = 3600;
/// The check gives up after this long.
const TIMEOUT: Duration = Duration::from_secs(15);

/// `<cache>/update.json`: when the last check succeeded and was tried (unix seconds), the newest release
/// it saw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub checked: Option<i64>,
    pub tried: Option<i64>,
    pub latest: Option<String>,
}

fn mark_path() -> PathBuf {
    paths::cache_dir().join("update.json")
}

impl Mark {
    pub fn load() -> Mark {
        let Ok(text) = fs::read_to_string(mark_path()) else { return Mark::default() };
        let Ok(v) = serde_json::from_str::<Value>(&text) else { return Mark::default() };
        Mark {
            checked: v.get("checked").and_then(Value::as_i64),
            tried: v.get("tried").and_then(Value::as_i64),
            latest: v.get("latest").and_then(Value::as_str).map(str::to_string),
        }
    }

    fn save(&self) -> Result<()> {
        let dir = paths::cache_dir();
        paths::create_private_dir(&dir).at(&dir)?;
        let path = mark_path();
        let text = json!({"checked": self.checked, "tried": self.tried, "latest": self.latest}).to_string();
        let tmp = dir.join(".update.json.part");
        fs::write(&tmp, text).at(&tmp)?;
        paths::chmod(&tmp, 0o600).at(&tmp)?;
        fs::rename(&tmp, &path).at(&path)
    }

    /// The newest release seen, when it is newer than this binary.
    pub fn newer(&self) -> Option<&str> {
        self.latest.as_deref().filter(|l| parse_version(l) > parse_version(VERSION))
    }
}

/// The check is on: the config does not turn it off and neither does `VIBERDB_NO_UPDATE_CHECK=1`.
pub fn enabled(cfg: &Config) -> bool {
    cfg.check_days > 0 && std::env::var(OFF_VAR).map_or(true, |v| v != "1")
}

/// The check is to be started now (`now`: unix seconds).
pub fn due(cfg: &Config, mark: &Mark, now: i64) -> bool {
    enabled(cfg) && time_passed(cfg, mark, now)
}

/// The period passed since the last check and the retry time since the last try (a clock set back counts
/// as passed).
fn time_passed(cfg: &Config, mark: &Mark, now: i64) -> bool {
    let period = i64::from(cfg.check_days) * 86_400;
    mark.checked.is_none_or(|c| now - c >= period || c > now)
        && mark.tried.is_none_or(|t| now - t >= RETRY_SECONDS || t > now)
}

/// The line for stderr when a newer release is out and the check is on.
pub fn notice(cfg: &Config, mark: &Mark) -> Option<String> {
    let latest = mark.newer().filter(|_| enabled(cfg))?;
    let how = match std::env::current_exe() {
        Ok(exe) if crate::setup::from_npm(&exe) => crate::setup::NPM_UPDATE,
        _ => "viberdb upgrade",
    };
    Some(format!("viberdb: version {latest} is out (this is {VERSION}); update: {how}"))
}

/// How to open the history in the browser, the line of `install`, `upgrade` and of the first command (spec 022
/// FR-030).
pub const WEB_HINT: &str = "the history opens in the browser: the viberdb shortcut, or viberdb web";

/// `<cache>/web-told`: the line of the web interface was shown (a file of its own: the check rewrites
/// update.json with what it read before its request).
fn web_told_path() -> PathBuf {
    paths::cache_dir().join("web-told")
}

/// The line that tells once that the history opens in the browser: only to a person (stderr on a terminal),
/// then marked; `install` and `upgrade` mark it by telling it themselves.
pub fn web_hint(terminal: bool) -> Option<String> {
    web_hint_at(&web_told_path(), terminal)
}

fn web_hint_at(told: &std::path::Path, terminal: bool) -> Option<String> {
    if !terminal || told.exists() {
        return None;
    }
    mark_told(told);
    Some("viberdb: the history also opens in the browser: viberdb web".to_string())
}

/// Marks the line of the web interface as told.
pub fn web_told() {
    mark_told(&web_told_path());
}

/// A mark that cannot be written is told again next time: nothing to fail for.
fn mark_told(told: &std::path::Path) {
    if let Some(dir) = told.parent()
        && paths::create_private_dir(dir).is_ok()
    {
        let _ = fs::write(told, VERSION);
    }
}

/// The check itself (`viberdb __check-update`): at most one at a time (a lock next to the mark); records the
/// try first, so a failing check is not started again by every command.
pub fn check(now: i64) -> Result<()> {
    let dir = paths::cache_dir();
    paths::create_private_dir(&dir).at(&dir)?;
    let lock_path = dir.join("update.lock");
    let lock = File::options().create(true).truncate(false).write(true).open(&lock_path).at(&lock_path)?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let mut mark = Mark::load();
    mark.tried = Some(now);
    mark.save()?;
    let url = net::final_url_within(&format!("https://github.com/{REPO}/releases/latest"), TIMEOUT)?;
    if let Some(tag) = tag_of_url(&url).filter(|t| parse_version(t).is_some()) {
        mark.latest = Some(plain_version(tag).to_string());
        mark.checked = Some(now);
        mark.save()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400;

    fn cfg(days: u32) -> Config {
        Config { check_days: days, ..crate::base::config::Config::defaults(PathBuf::new()) }
    }

    #[test]
    fn when_the_check_is_due() {
        let now = 1_800_000_000;
        let none = Mark::default();
        let fresh = Mark { checked: Some(now - DAY), tried: Some(now - DAY), latest: None };
        let old = Mark { checked: Some(now - 8 * DAY), tried: Some(now - 8 * DAY), latest: None };
        let failing = Mark { checked: Some(now - 8 * DAY), tried: Some(now - 60), latest: None };
        assert!(time_passed(&cfg(7), &none, now), "never checked");
        assert!(!time_passed(&cfg(7), &fresh, now));
        assert!(time_passed(&cfg(7), &old, now));
        assert!(!time_passed(&cfg(7), &failing, now), "tried a minute ago");
        assert!(time_passed(&cfg(7), &Mark { checked: Some(now + DAY), ..fresh }, now), "a clock set back");
        assert!(!due(&cfg(0), &none, now), "0 turns it off");
        assert_eq!(std::env::var(OFF_VAR).as_deref(), Ok("1"), "tests run with the check off (.cargo/config.toml)");
        assert!(!due(&cfg(7), &none, now), "the variable turns it off");
    }

    #[test]
    fn the_web_interface_is_told_once_and_only_to_a_terminal() {
        let dir = tempfile::tempdir().expect("a temp dir");
        let told = dir.path().join("cache").join("web-told");
        assert_eq!(web_hint_at(&told, false), None, "a script is not told");
        assert!(!told.exists(), "nor marked");
        let line = web_hint_at(&told, true).expect("a person is told");
        assert!(line.contains("viberdb web"), "{line}");
        assert!(told.exists());
        assert_eq!(web_hint_at(&told, true), None, "once");
    }

    #[test]
    fn a_newer_release_only() {
        let mark = |l: &str| Mark { latest: Some(l.into()), ..Mark::default() };
        assert_eq!(mark("999.0.0").newer(), Some("999.0.0"));
        assert_eq!(mark(VERSION).newer(), None);
        assert_eq!(mark("0.0.1").newer(), None);
        assert_eq!(mark("garbage").newer(), None);
        assert_eq!(Mark::default().newer(), None);
        assert_eq!(notice(&cfg(0), &mark("999.0.0")), None, "off: quiet");
    }
}
