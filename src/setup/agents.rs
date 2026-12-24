//! viberdb in the agents of this user (spec 019 FR-006): the skill (`skills/viberdb/SKILL.md`, carried in
//! the binary) in the skill directories of agents with a command line, and the MCP server in the settings
//! of agents that take one. The MCP server is registered with the full path of the installed viberdb:
//! applications (Claude Desktop, Cursor, VS Code) do not start from a terminal and do not see its PATH.
//!
//! * An agent with a command of its own is told with it: Claude Code (`claude mcp add --scope user`),
//!   Codex (`codex mcp add`), Gemini CLI (`gemini mcp add --scope user`), VS Code (`code --add-mcp`).
//! * Claude Desktop and Cursor: their JSON (`mcpServers`) is edited; the previous file is kept in the
//!   cache directory (`agent-backups/`); a file that is not JSON is left alone and the entry to add is
//!   printed.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Map, Value, json};

use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{self, show};
use crate::base::platform;

/// The name of the skill and of the MCP server.
pub const NAME: &str = "viberdb";

/// The skill as the binary carries it.
pub fn skill_text() -> Result<String> {
    match super::files::text("skills/viberdb/SKILL.md") {
        Some(t) => Ok(t.into_owned()),
        None => fail("the binary carries no skill"),
    }
}

fn claude_dir() -> PathBuf {
    std::env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(|| platform::home().join(".claude"), PathBuf::from)
}

/// Where the skill goes: Claude Code and the shared directory that Codex, Gemini CLI, OpenCode and
/// other agents read.
pub fn skill_files() -> Vec<PathBuf> {
    [claude_dir().join("skills"), platform::home().join(".agents/skills")]
        .into_iter()
        .map(|d| d.join(NAME).join("SKILL.md"))
        .collect()
}

/// A skill file viberdb wrote (its front matter names it), not one of the same name by someone else.
fn is_ours(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|t| t.starts_with("---\nname: viberdb\n"))
}

/// Writes the skill into every skill directory; the files written.
pub fn install_skill() -> Result<Vec<PathBuf>> {
    let text = skill_text()?;
    let mut out = Vec::new();
    for f in skill_files() {
        if f.exists() && !is_ours(&f) {
            return fail(format!("{} is not the skill of viberdb; move it away first", show(&f)));
        }
        let dir = f.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(dir).at(dir)?;
        fs::write(&f, &text).at(&f)?;
        out.push(f);
    }
    Ok(out)
}

/// Writes the skill again where it is installed (`install`, `upgrade` with the new binary); the files.
pub fn refresh_skill() -> Result<Vec<PathBuf>> {
    let text = skill_text()?;
    let mut out = Vec::new();
    for f in skill_files().into_iter().filter(|f| is_ours(f)) {
        if fs::read_to_string(&f).ok().as_deref() != Some(text.as_str()) {
            fs::write(&f, &text).at(&f)?;
            out.push(f);
        }
    }
    Ok(out)
}

/// Removes the skill of viberdb (and its directory when it is empty then); the files removed.
pub fn remove_skill() -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for f in skill_files().into_iter().filter(|f| is_ours(f)) {
        fs::remove_file(&f).at(&f)?;
        if let Some(d) = f.parent() {
            let _ = fs::remove_dir(d);
        }
        out.push(f);
    }
    Ok(out)
}

/// The agents `install --mcp` knows.
pub const AGENTS: [&str; 6] = ["claude-code", "codex", "gemini", "vscode", "claude-desktop", "cursor"];

fn appdata() -> PathBuf {
    std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map_or_else(|| platform::home().join("AppData/Roaming"), PathBuf::from)
}

/// The settings file an agent keeps its MCP servers in, and the key of the servers there.
fn settings(agent: &str) -> Option<(PathBuf, &'static str)> {
    let home = platform::home();
    let app = |name: &str| {
        if cfg!(target_os = "macos") {
            home.join("Library/Application Support").join(name)
        } else if cfg!(windows) {
            appdata().join(name)
        } else {
            home.join(".config").join(name)
        }
    };
    Some(match agent {
        "claude-code" => (
            std::env::var_os("CLAUDE_CONFIG_DIR")
                .filter(|v| !v.is_empty())
                .map_or(home, PathBuf::from)
                .join(".claude.json"),
            "mcpServers",
        ),
        "gemini" => (home.join(".gemini/settings.json"), "mcpServers"),
        "vscode" => (app("Code").join("User/mcp.json"), "servers"),
        "claude-desktop" => (app("Claude").join("claude_desktop_config.json"), "mcpServers"),
        "cursor" => (home.join(".cursor/mcp.json"), "mcpServers"),
        _ => return None,
    })
}

fn codex_config() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| platform::home().join(".codex"), PathBuf::from)
        .join("config.toml")
}

/// A JSON settings file: {} when it is missing or empty, None when it is not JSON (a BOM is fine).
fn read_json(path: &Path) -> Option<Map<String, Value>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(Map::new()),
        Err(_) => return None,
    };
    let text = text.trim_start_matches('\u{feff}');
    if text.trim().is_empty() {
        return Some(Map::new());
    }
    match serde_json::from_str(text) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

/// Whether viberdb is in the MCP servers of `agent`.
pub fn registered(agent: &str) -> bool {
    if agent == "codex" {
        return fs::read_to_string(codex_config())
            .is_ok_and(|t| t.lines().any(|l| l.trim() == format!("[mcp_servers.{NAME}]")));
    }
    let Some((path, key)) = settings(agent) else { return false };
    read_json(&path).is_some_and(|m| m.get(key).and_then(|s| s.get(NAME)).is_some())
}

/// Whether the agent is on this machine: its command, or the directory of its settings.
pub fn present(agent: &str) -> bool {
    let command = match agent {
        "claude-code" => "claude",
        "codex" => "codex",
        "gemini" => "gemini",
        "vscode" => "code",
        "cursor" => "cursor",
        _ => "",
    };
    (!command.is_empty() && which(command).is_some())
        || settings(agent).is_some_and(|(p, _)| p.parent().is_some_and(Path::is_dir))
}

/// A command in PATH (on Windows also with .cmd and .exe).
fn which(command: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{command}.cmd"), format!("{command}.exe"), command.to_string()]
    } else {
        vec![command.to_string()]
    };
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// Runs a command of an agent; Err with what it said.
fn run(program: &Path, args: &[String]) -> std::result::Result<(), String> {
    let out =
        Command::new(program).args(args).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let text =
        String::from_utf8_lossy(if out.stderr.is_empty() { &out.stdout } else { &out.stderr }).trim().to_string();
    Err(text.lines().last().unwrap_or("failed").to_string())
}

/// The command an agent with a command line is told with, or None for the JSON ones.
fn command(agent: &str, exe: &str, add: bool) -> Option<(&'static str, Vec<String>)> {
    let s = |a: &[&str]| a.iter().map(|x| (*x).to_string()).collect::<Vec<_>>();
    Some(match (agent, add) {
        ("claude-code", true) => ("claude", s(&["mcp", "add", "--scope", "user", NAME, "--", exe, "mcp"])),
        ("claude-code", false) => ("claude", s(&["mcp", "remove", "--scope", "user", NAME])),
        ("codex", true) => ("codex", s(&["mcp", "add", NAME, "--", exe, "mcp"])),
        ("codex", false) => ("codex", s(&["mcp", "remove", NAME])),
        ("gemini", true) => ("gemini", s(&["mcp", "add", "--scope", "user", NAME, exe, "mcp"])),
        ("gemini", false) => ("gemini", s(&["mcp", "remove", "--scope", "user", NAME])),
        ("vscode", true) => {
            ("code", vec!["--add-mcp".into(), json!({"name": NAME, "command": exe, "args": ["mcp"]}).to_string()])
        }
        _ => return None,
    })
}

/// Writes a JSON settings file whole through a temporary file, keeping a symlink a symlink.
fn write_json(path: &Path, data: &Map<String, Value>) -> Result<()> {
    let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(dir) = real.parent() {
        fs::create_dir_all(dir).at(dir)?;
    }
    let tmp = real.with_extension("viberdb.tmp");
    let text = serde_json::to_string_pretty(&Value::Object(data.clone())).unwrap_or_default() + "\n";
    fs::write(&tmp, text).at(&tmp)?;
    fs::rename(&tmp, &real).at(&real)
}

/// The previous settings file, kept before an edit; its copy.
fn keep_copy(path: &Path) -> Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let dir = paths::cache_dir().join("agent-backups");
    paths::create_private_dir(&dir).at(&dir)?;
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let copy = dir.join(format!("{stem}-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    fs::copy(path, &copy).at(&copy)?;
    Ok(Some(copy))
}

/// Adds viberdb to (or removes it from) the servers of a JSON settings file; the line to print.
fn edit_json(agent: &str, exe: &str, add: bool) -> Result<String> {
    let Some((path, key)) = settings(agent) else { return fail(format!("{agent}: no settings file")) };
    let entry = json!({"command": exe, "args": ["mcp"]});
    let Some(mut data) = read_json(&path) else {
        return Ok(format!(
            "{agent}: {} is not plain JSON, left alone; {} yourself: {}",
            show(&path),
            if add { "add" } else { "remove" },
            json!({key: {NAME: entry}})
        ));
    };
    let servers = data.entry(key.to_string()).or_insert_with(|| Value::Object(Map::new()));
    let Some(servers) = servers.as_object_mut() else {
        return Ok(format!("{agent}: {key} in {} is not an object, left alone", show(&path)));
    };
    if add {
        servers.insert(NAME.to_string(), entry);
    } else if servers.remove(NAME).is_none() {
        return Ok(format!("{agent}: not registered"));
    }
    let copy = keep_copy(&path)?;
    write_json(&path, &data)?;
    let kept = copy.map(|c| format!(" (the previous file: {})", show(&c))).unwrap_or_default();
    Ok(format!("{agent}: {} {}{kept}", if add { "registered in" } else { "removed from" }, show(&path)))
}

/// Registers the MCP server `exe mcp` in `agent`; the line to print.
pub fn add_mcp(agent: &str, exe: &Path) -> Result<String> {
    let exe = exe.to_string_lossy().into_owned();
    if registered(agent) {
        return Ok(format!("{agent}: already registered"));
    }
    if !present(agent) {
        return Ok(format!("{agent}: not found on this machine (no command, no settings directory)"));
    }
    match command(agent, &exe, true) {
        None => edit_json(agent, &exe, true),
        Some((program, args)) => match which(program) {
            None => {
                Ok(format!("{agent}: the command {program} is not here; run it yourself: {program} {}", args.join(" ")))
            }
            Some(p) => Ok(match run(&p, &args) {
                Ok(()) => format!("{agent}: registered"),
                Err(e) => format!("{agent}: not registered ({e}); run it yourself: {program} {}", args.join(" ")),
            }),
        },
    }
}

/// Removes the MCP server from every agent that has it; the lines to print.
pub fn remove_mcp() -> Result<Vec<String>> {
    let mut out = Vec::new();
    for agent in AGENTS.into_iter().filter(|a| registered(a)) {
        // VS Code has no command that removes a server: its mcp.json is edited
        let line = match command(agent, "", false) {
            Some((program, args)) if agent != "vscode" => match which(program).map(|p| run(&p, &args)) {
                Some(Ok(())) => format!("{agent}: removed"),
                Some(Err(e)) => format!("{agent}: not removed ({e}); run it yourself: {program} {}", args.join(" ")),
                None => {
                    format!("{agent}: the command {program} is not here; run it yourself: {program} {}", args.join(" "))
                }
            },
            _ => edit_json(agent, "", false)?,
        };
        out.push(line);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skill_is_carried_with_its_front_matter() {
        let t = skill_text().unwrap();
        assert!(t.starts_with("---\nname: viberdb\ndescription: "), "{}", &t[..60]);
        let version = format!("  version: \"{}\"\n", env!("CARGO_PKG_VERSION"));
        assert!(t.contains(&version), "the skill has the version of the crate");
    }

    #[test]
    fn commands_of_agents() {
        let (p, a) = command("claude-code", "/bin/viberdb", true).unwrap();
        assert_eq!((p, a.join(" ").as_str()), ("claude", "mcp add --scope user viberdb -- /bin/viberdb mcp"));
        let (p, a) = command("vscode", "/bin/viberdb", true).unwrap();
        assert_eq!(p, "code");
        assert_eq!(a[1], r#"{"name":"viberdb","command":"/bin/viberdb","args":["mcp"]}"#);
        assert!(command("cursor", "/bin/viberdb", true).is_none(), "edited as JSON");
        assert_eq!(command("gemini", "", false).unwrap().1.join(" "), "mcp remove --scope user viberdb");
    }
}
