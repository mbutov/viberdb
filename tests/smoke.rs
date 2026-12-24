//! End-to-end check on the local Viber profile; does nothing where there is none (CI).
//! The history stays private: the test checks the shape of the output and never prints it (assertion
//! messages carry only the exit status and stderr, which has no data); the decrypted copy goes into a
//! temporary cache that is deleted afterwards, not into the cache of the user.
//! VIBERDB_NO_SMOKE=1 skips it: for sessions that must not touch the real history.
#![allow(clippy::print_stderr, reason = "the test says why it was skipped")]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// The Viber profile of this machine, as the program looks for it, with at least one account in it
/// (a Viber that was never signed in, or whose data was wiped, has `config.db` and no account).
fn have_profile() -> bool {
    let var = |n: &str| PathBuf::from(std::env::var(n).unwrap_or_default());
    let profile = if cfg!(windows) {
        var("APPDATA").join("ViberPC")
    } else if cfg!(target_os = "macos") {
        var("HOME").join("Library/Application Support/ViberPC")
    } else {
        var("HOME").join(".ViberPC")
    };
    let account = |e: std::fs::DirEntry| e.path().join("viber.db").is_file();
    profile.join("config.db").is_file()
        && std::fs::read_dir(&profile).is_ok_and(|mut d| d.any(|e| e.is_ok_and(account)))
}

fn run(cache: &Path, args: &[&str]) -> Output {
    let r = Command::new(BIN).arg("--format").arg("json").args(args).env("XDG_CACHE_HOME", cache).output().unwrap();
    assert!(r.status.success(), "viberdb {}: {:?}: {}", args[0], r.status, String::from_utf8_lossy(&r.stderr));
    r
}

fn json_lines(cache: &Path, args: &[&str]) -> Vec<serde_json::Value> {
    let out = String::from_utf8(run(cache, args).stdout).unwrap();
    out.lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn info_chats_messages() {
    if !have_profile() {
        eprintln!("no local Viber profile with an account, skipped");
        return;
    }
    if std::env::var_os("VIBERDB_NO_SMOKE").is_some_and(|v| v == "1") {
        eprintln!("VIBERDB_NO_SMOKE=1, skipped");
        return;
    }
    let cache = tempfile::tempdir().unwrap();
    let info: serde_json::Value = serde_json::from_slice(&run(cache.path(), &["info"]).stdout).unwrap();
    assert!(["machine-id", "username", "explicit"].contains(&info["key_scheme"].as_str().unwrap_or("")));
    assert_eq!(info["sync"].as_str(), Some("fresh"));
    let chats = json_lines(cache.path(), &["chats", "--limit", "3"]);
    assert!(!chats.is_empty());
    let id = chats[0]["id"].to_string();
    let msgs = json_lines(cache.path(), &["messages", &id, "--last", "2"]);
    assert!(msgs.iter().all(|m| m.get("sender").is_some()));
}
