//! The documentation for agents names every command, so it does not go stale.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_viberdb");

/// The commands listed by `viberdb --help` (without `help`).
fn commands() -> Vec<String> {
    let out = Command::new(BIN).arg("--help").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    text.lines()
        .skip_while(|l| !l.starts_with("Commands:"))
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .filter_map(|l| l.split_whitespace().next().map(str::to_string))
        .filter(|c| c != "help")
        .collect()
}

#[test]
fn llms_txt_and_agents_md_name_every_command() {
    let commands = commands();
    assert!(commands.len() > 10, "{commands:?}");
    for (file, text) in [("llms.txt", include_str!("../llms.txt")), ("AGENTS.md", include_str!("../AGENTS.md"))] {
        for c in &commands {
            assert!(text.contains(&format!("`{c}")), "{file} does not mention the command {c}");
        }
    }
}
