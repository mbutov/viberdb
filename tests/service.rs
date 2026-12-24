//! `install --service backup DIR` and `uninstall --service` (spec 018 FR-005, FR-006) in a temporary home:
//! `systemctl` and `launchctl` are scripts that only write down how they were called.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Home {
        let h = Home { dir: tempfile::tempdir().unwrap() };
        let tools = h.path("tools");
        fs::create_dir_all(&tools).unwrap();
        for tool in ["systemctl", "launchctl"] {
            let p = tools.join(tool);
            let calls = h.path("calls");
            fs::write(&p, format!("#!/bin/sh\necho \"{tool} $*\" >> '{}'\n", calls.display())).unwrap();
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        }
        fs::create_dir_all(h.path("backup")).unwrap();
        h
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn run(&self, args: &[&str]) -> (i32, String, String) {
        let path = format!("{}:{}", self.path("tools").display(), std::env::var("PATH").unwrap_or_default());
        let r = Command::new(BIN)
            .args(args)
            .env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_BIN_HOME", self.path("bin"))
            .env_remove("VIBERDB_CONFIG")
            .env("PATH", path)
            .output()
            .unwrap();
        let s = |b: Vec<u8>| String::from_utf8(b).unwrap();
        (r.status.code().unwrap_or(-1), s(r.stdout), s(r.stderr))
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.path("calls")).unwrap_or_default()
    }

    fn config(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.path("Library/Application Support/viberdb/config.toml")
        } else {
            self.path("config/viberdb/config.toml")
        }
    }

    fn definition(&self) -> PathBuf {
        if cfg!(target_os = "macos") {
            self.path("Library/LaunchAgents/io.github.mbutov.viberdb.backup.plist")
        } else {
            self.path("config/systemd/user/viberdb-backup.service")
        }
    }
}

/// `info` on a profile without accounts.
fn info(h: &Home) -> serde_json::Value {
    let profile = h.path("ViberPC");
    if !profile.exists() {
        fs::create_dir_all(&profile).unwrap();
        rusqlite::Connection::open(profile.join("config.db"))
            .unwrap()
            .execute_batch("create table Accounts(ID TEXT, NickName TEXT, TimeStamp INT, IsDefault INT);")
            .unwrap();
    }
    let (_, out, err) = h.run(&["--profile", profile.to_str().unwrap(), "--format", "json", "info"]);
    serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out} {err}"))
}

#[test]
#[allow(clippy::cognitive_complexity, reason = "one scenario checked step by step")]
fn the_service_is_registered_and_removed() {
    let h = Home::new();
    let backup = h.path("backup");
    let b = backup.to_str().unwrap();
    // --dry-run: the settings and the definition, nothing written or run
    let (rc, out, err) = h.run(&["install", "--service", "backup", b, "--every", "90", "--dry-run"]);
    assert_eq!((rc, err.as_str()), (0, ""), "{out}");
    assert!(out.contains(&format!("[backup]\ndir = \"{b}\"\nevery = 90\n")), "{out}");
    assert!(out.contains("backup") && out.contains("--follow"), "{out}");
    assert!(!h.config().exists() && !h.definition().exists() && h.calls().is_empty());

    let (rc, out, err) = h.run(&["install", "--service", "backup", b, "--every", "90"]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(out.contains(&format!("the service keeps the backup in {b} up to date (at most every 90 s)")), "{out}");
    assert!(h.path("bin/viberdb").is_file(), "the binary is installed for the service");
    let def = fs::read_to_string(h.definition()).unwrap();
    assert!(def.contains(&h.path("bin/viberdb").display().to_string()), "{def}");
    assert!(def.contains(&h.config().display().to_string()), "the config is named: {def}");
    assert_eq!(fs::read_to_string(h.config()).unwrap(), format!("[backup]\ndir = \"{b}\"\nevery = 90\n"));
    let calls = h.calls();
    if cfg!(target_os = "macos") {
        assert!(calls.contains("launchctl bootstrap gui/"), "{calls}");
    } else {
        assert!(calls.contains("systemctl --user enable viberdb-backup.service"), "{calls}");
        assert!(calls.contains("systemctl --user restart viberdb-backup.service"), "{calls}");
    }
    let svc = &info(&h)["service"];
    assert_eq!((svc["dir"].as_str(), svc["every"].as_i64()), (Some(b), Some(90)), "{svc}");

    let (rc, out, _) = h.run(&["uninstall", "--service"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("stopped the service and removed "), "{out}");
    assert!(!h.definition().exists());
    assert_eq!(fs::read_to_string(h.config()).unwrap(), "", "the table is gone");
    assert!(h.path("bin/viberdb").is_file(), "--service keeps the binary");
    assert!(info(&h)["service"].is_null());
    let (_, out, _) = h.run(&["uninstall", "--service"]);
    assert_eq!(out.trim(), "no service to remove");
}

#[test]
fn the_service_needs_an_existing_directory() {
    let h = Home::new();
    let missing = h.path("nope");
    let (rc, _, err) = h.run(&["install", "--service", "backup", missing.to_str().unwrap()]);
    assert_eq!(rc, 1);
    assert!(err.contains("does not exist or is not a directory"), "{err}");
    let (rc, _, err) = h.run(&["install", "--service", "backup"]);
    assert!(rc == 1 && err.contains("BACKUP_DIR"), "{err}");
    assert!(!Path::new(&h.definition()).exists());
}

#[test]
fn follow_takes_the_directory_from_the_config() {
    let h = Home::new();
    let (rc, _, err) = h.run(&["--profile", "/nonexistent", "backup", "--follow"]);
    assert_eq!(rc, 1);
    assert!(err.contains("backup --follow needs DIR (") && err.contains("has no [backup] dir"), "{err}");
}
