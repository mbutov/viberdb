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
    for (file, text) in [
        ("llms.txt", include_str!("../llms.txt")),
        ("llms.ru.txt", include_str!("../llms.ru.txt")),
        ("AGENTS.md", include_str!("../AGENTS.md")),
    ] {
        for c in &commands {
            assert!(text.contains(&format!("`{c}")), "{file} does not mention the command {c}");
        }
    }
}

/// The levels of the headings of a Markdown file, code blocks skipped.
fn heading_levels(text: &str) -> Vec<usize> {
    let mut in_code = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if !in_code && line.starts_with('#') {
            out.push(line.chars().take_while(|c| *c == '#').count());
        }
    }
    out
}

fn pages(lang: &str) -> Vec<String> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join(lang);
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    names
}

#[test]
fn the_site_has_the_same_pages_and_headings_in_both_languages() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs");
    let (en, ru) = (pages("en"), pages("ru"));
    assert_eq!(en, ru, "docs/en and docs/ru have different pages");
    for page in &en {
        let read = |lang: &str| std::fs::read_to_string(root.join(lang).join(page)).unwrap();
        assert_eq!(
            heading_levels(&read("en")),
            heading_levels(&read("ru")),
            "headings of {page} differ between en and ru"
        );
    }
    for lang in ["en", "ru"] {
        let index = std::fs::read_to_string(root.join(lang).join("index.md")).unwrap();
        for c in commands() {
            assert!(index.contains(&format!("`{c}")), "docs/{lang}/index.md does not mention the command {c}");
        }
    }
}

#[test]
fn llms_txt_has_the_same_headings_in_both_languages() {
    assert_eq!(
        heading_levels(include_str!("../llms.txt")),
        heading_levels(include_str!("../llms.ru.txt")),
        "headings of llms.txt and llms.ru.txt differ"
    );
}

#[test]
fn docs_prints_both_languages() {
    let run = |args: &[&str]| {
        let out = Command::new(BIN).arg("docs").args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    assert_eq!(run(&[]).trim_end(), include_str!("../llms.txt").trim_end());
    assert_eq!(run(&["--lang", "ru"]).trim_end(), include_str!("../llms.ru.txt").trim_end());
    let ru = run(&["schema", "--lang", "ru"]);
    assert!(ru.starts_with(include_str!("../docs/ru/schema.md").lines().next().unwrap()), "{ru:.80}");
    assert!(run(&["--full", "--lang", "ru"]).contains(include_str!("../docs/ru/versions.md")));
    let bad = Command::new(BIN).args(["docs", "--lang", "de"]).output().unwrap();
    assert!(!bad.status.success());
}

/// The Russian texts link the Russian files of the site (`/ru/llms.txt`), not the English ones.
#[test]
fn russian_texts_link_the_russian_llms_txt() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<std::path::PathBuf> = pages("ru").iter().map(|p| root.join("docs").join("ru").join(p)).collect();
    files.extend([root.join("README.ru.md"), root.join("llms.ru.txt")]);
    for f in files {
        let text = std::fs::read_to_string(&f).unwrap();
        for (n, line) in text.lines().enumerate() {
            assert!(
                !line.contains("mbutov.github.io/viberdb/llms"),
                "{}:{}: the English llms file in a Russian text",
                f.display(),
                n + 1
            );
        }
    }
}
