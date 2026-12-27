//! `install --service backup DIR` and `uninstall --service` (spec 018 FR-005, FR-006), `install --skill`
//! and `--mcp AGENT` (spec 019 FR-006) in a temporary home: `systemctl`, `launchctl` and `claude` are
//! scripts that only write down how they were called (`claude` also keeps what it was told in
//! ~/.claude.json, as Claude Code does).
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
        for tool in ["systemctl", "launchctl", "claude"] {
            let p = tools.join(tool);
            let calls = h.path("calls");
            let mut script = format!("#!/bin/sh\necho \"{tool} $*\" >> '{}'\n", calls.display());
            if tool != "claude" {
                // after a stop the service ends a little later: `ending` holds how many more queries see it
                let ending = h.path("ending");
                script += &format!(
                    "case \"$*\" in *is-active*|print*) n=0; [ -f '{0}' ] && read -r n < '{0}'; \
                     if [ \"$n\" -gt 0 ]; then echo $((n - 1)) > '{0}'; echo deactivating; exit 0; fi; \
                     echo inactive; exit 3;; esac\n",
                    ending.display()
                );
            }
            if tool == "claude" {
                let cfg = h.path(".claude.json");
                script += &format!(
                    "case \"$2\" in add) echo '{{\"mcpServers\": {{\"viberdb\": {{}}}}}}' > '{0}';; \
                     remove) echo '{{}}' > '{0}';; esac\n",
                    cfg.display()
                );
            }
            fs::write(&p, script).unwrap();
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
        // only the stub tools: the agents installed on the machine are not reached
        let path = self.path("tools").display().to_string();
        let r = Command::new(BIN)
            .args(args)
            .env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("XDG_CACHE_HOME", self.path("cache"))
            .env("XDG_DATA_HOME", self.path("data"))
            .env("XDG_BIN_HOME", self.path("bin"))
            .env_remove("VIBERDB_CONFIG")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("VIBERDB_NPM")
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

    // the service is still writing for two more queries: uninstall waits for its end before it goes on
    fs::write(h.path("ending"), "2").unwrap();
    let before = h.calls().len();
    let (rc, out, _) = h.run(&["uninstall", "--service"]);
    assert_eq!(rc, 0);
    assert!(out.starts_with("stopped the service and removed "), "{out}");
    let query = if cfg!(target_os = "macos") { "launchctl print" } else { "systemctl --user is-active" };
    assert_eq!(h.calls()[before..].matches(query).count(), 3, "asked until it ended");
    assert!(!h.definition().exists());
    assert_eq!(fs::read_to_string(h.config()).unwrap(), "", "the table is gone");
    assert!(h.path("bin/viberdb").is_file(), "--service keeps the binary");
    assert!(info(&h)["service"].is_null());
    let (_, out, _) = h.run(&["uninstall", "--service"]);
    assert_eq!(out.trim(), "no service to remove");
}

/// Spec 022 FR-025: every install puts the shortcut that opens the archive; uninstall takes it away.
#[test]
fn install_puts_a_shortcut_and_uninstall_takes_it() {
    let h = Home::new();
    let (rc, out, err) = h.run(&["install"]);
    assert_eq!(rc, 0, "{out}{err}");
    let link = if cfg!(target_os = "macos") {
        h.path("Applications/viberdb.app/Contents/MacOS/viberdb")
    } else {
        h.path("data/applications/viberdb.desktop")
    };
    let text = fs::read_to_string(&link).unwrap_or_else(|e| panic!("{}: {e}\n{out}", link.display()));
    assert!(text.contains(&h.path("bin/viberdb").display().to_string()) && text.contains("web --idle 10"), "{text}");
    assert!(out.contains("the shortcut: "), "{out}");
    if cfg!(target_os = "macos") {
        let icon = fs::read(h.path("Applications/viberdb.app/Contents/Resources/viberdb.icns")).unwrap();
        assert!(icon.starts_with(b"icns") && icon.len() > 1000, "the icon of the application");
    } else {
        assert!(h.path("data/viberdb/viberdb.svg").is_file(), "the icon of the entry");
    }
    let (rc, out, _) = h.run(&["uninstall"]);
    assert_eq!(rc, 0, "{out}");
    assert!(!link.exists(), "{out}");
}

/// Spec 022 User Story 8: `--web` writes `[backup] web` (and its port); the keys of the owner in `[backup]` (the
/// chat filter) stay through install and uninstall.
#[test]
fn the_service_with_the_web_interface_keeps_the_owner_s_keys() {
    let h = Home::new();
    let backup = h.path("backup");
    let b = backup.to_str().unwrap();
    let (rc, out, _) = h.run(&["install", "--service", "backup", b, "--web", "--web-port", "8500", "--dry-run"]);
    assert!(rc == 0 && out.contains("every = 60\nweb = true\nweb_port = 8500\n"), "{out}");
    fs::create_dir_all(h.config().parent().unwrap()).unwrap();
    fs::write(h.config(), "[backup]\nkinds = [\"direct\"]\n").unwrap();
    let (rc, out, err) = h.run(&["install", "--service", "backup", b, "--web"]);
    assert_eq!(rc, 0, "{out}{err}");
    let text = fs::read_to_string(h.config()).unwrap();
    assert_eq!(text, format!("[backup]\nkinds = [\"direct\"]\ndir = \"{b}\"\nevery = 60\nweb = true\n"));
    let (rc, _, _) = h.run(&["install", "--service", "backup", b]);
    assert_eq!(rc, 0);
    assert!(!fs::read_to_string(h.config()).unwrap().contains("web"), "a reinstall without --web turns it off");
    let (rc, _, _) = h.run(&["uninstall", "--service"]);
    assert_eq!(rc, 0);
    assert_eq!(fs::read_to_string(h.config()).unwrap(), "[backup]\nkinds = [\"direct\"]\n", "the chat filter stays");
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

fn cursor_settings(h: &Home) -> serde_json::Value {
    serde_json::from_str(&fs::read_to_string(h.path(".cursor/mcp.json")).unwrap()).unwrap()
}

#[test]
#[allow(clippy::cognitive_complexity, reason = "one scenario checked step by step")]
fn the_skill_and_the_mcp_server_go_into_the_agents_and_away() {
    let h = Home::new();
    // Cursor with a server of its own, which stays
    fs::create_dir_all(h.path(".cursor")).unwrap();
    fs::write(h.path(".cursor/mcp.json"), r#"{"mcpServers": {"other": {"command": "x"}}, "keep": 1}"#).unwrap();
    let (rc, out, err) = h.run(&["install", "--skill", "--mcp", "cursor", "--mcp", "claude-code", "--mcp", "codex"]);
    assert_eq!(rc, 0, "{out}{err}");
    let exe = h.path("bin/viberdb").display().to_string();
    for f in [".claude/skills/viberdb/SKILL.md", ".agents/skills/viberdb/SKILL.md"] {
        let text = fs::read_to_string(h.path(f)).unwrap();
        assert!(text.starts_with("---\nname: viberdb\n"), "{f}");
        assert!(out.contains(&format!("the skill: {}", h.path(f).display())), "{out}");
    }
    let c = cursor_settings(&h);
    assert_eq!(c["mcpServers"]["viberdb"], serde_json::json!({"command": exe, "args": ["mcp"]}));
    assert_eq!((c["mcpServers"]["other"]["command"].as_str(), c["keep"].as_i64()), (Some("x"), Some(1)));
    assert!(fs::read_dir(h.path("cache/viberdb/agent-backups")).unwrap().count() == 1, "the previous file is kept");
    assert!(h.calls().contains(&format!("claude mcp add --scope user viberdb -- {exe} mcp")), "{}", h.calls());
    assert!(out.contains("MCP server in codex: not found on this machine"), "{out}");
    let agents = &info(&h)["agents"];
    assert_eq!(agents["mcp"], serde_json::json!(["claude-code", "cursor"]), "{agents}");
    assert_eq!(agents["skill"].as_array().unwrap().len(), 2);

    // an install again leaves them as they are; a changed skill is written anew
    let (_, out, _) = h.run(&["install", "--mcp", "cursor"]);
    assert!(out.contains("MCP server in cursor: already registered"), "{out}");
    fs::write(h.path(".agents/skills/viberdb/SKILL.md"), "---\nname: viberdb\nold\n").unwrap();
    let (_, out, _) = h.run(&["install"]);
    assert!(out.contains("the skill: "), "refreshed: {out}");

    let (rc, out, err) = h.run(&["uninstall", "--keep-cache"]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(!h.path(".claude/skills/viberdb").exists() && !h.path(".agents/skills/viberdb").exists(), "{out}");
    let c = cursor_settings(&h);
    assert!(c["mcpServers"].get("viberdb").is_none() && c["mcpServers"].get("other").is_some(), "{c}");
    assert!(h.calls().contains("claude mcp remove --scope user viberdb"), "{}", h.calls());
    assert!(out.contains("MCP server in cursor: removed from "), "{out}");
}

#[test]
fn a_foreign_skill_of_the_same_name_is_left_alone() {
    let h = Home::new();
    fs::create_dir_all(h.path(".agents/skills/viberdb")).unwrap();
    fs::write(h.path(".agents/skills/viberdb/SKILL.md"), "---\nname: something else\n").unwrap();
    let (rc, _, err) = h.run(&["install", "--skill"]);
    assert_eq!(rc, 1);
    assert!(err.contains("is not the skill of viberdb"), "{err}");
    h.run(&["uninstall", "--keep-cache"]);
    assert!(h.path(".agents/skills/viberdb/SKILL.md").exists(), "not ours: kept");
}
