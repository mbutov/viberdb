//! End-to-end check on the local Viber profile; does nothing where there is none (CI).

use std::path::Path;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// The Viber profile and installation of this machine, as the program looks for them.
fn have_viber() -> bool {
    let var = |n: &str| std::path::PathBuf::from(std::env::var(n).unwrap_or_default());
    let home = var("HOME");
    let (profile, viber) = if cfg!(windows) {
        (var("APPDATA").join("ViberPC"), var("LOCALAPPDATA").join("Viber"))
    } else if cfg!(target_os = "macos") {
        (home.join("Library/Application Support/ViberPC"), Path::new("/Applications/Viber.app").to_path_buf())
    } else {
        (home.join(".ViberPC"), Path::new("/opt/viber").to_path_buf())
    };
    profile.join("config.db").is_file() && viber.is_dir()
}

fn json_lines(args: &[&str]) -> Vec<serde_json::Value> {
    let r = Command::new(BIN).arg("--format").arg("json").args(args).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let out = String::from_utf8(r.stdout).unwrap();
    out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn info_chats_messages() {
    if !have_viber() {
        eprintln!("no local Viber profile, skipped");
        return;
    }
    let r = Command::new(BIN).args(["--format", "json", "info"]).output().unwrap();
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    let info: serde_json::Value = serde_json::from_slice(&r.stdout).unwrap();
    assert!(["machine-id", "username", "explicit"].contains(&info["key_scheme"].as_str().unwrap_or("")));
    let chats = json_lines(&["chats", "--limit", "3"]);
    assert!(!chats.is_empty());
    let id = chats[0]["id"].to_string();
    let msgs = json_lines(&["messages", &id, "--last", "2"]);
    assert!(msgs.iter().all(|m| m.get("sender").is_some()));
}
