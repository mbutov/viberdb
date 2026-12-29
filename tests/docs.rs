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
        let usage = std::fs::read_to_string(root.join(lang).join("usage.md")).unwrap();
        for c in commands() {
            assert!(usage.contains(&format!("`{c}")), "docs/{lang}/usage.md does not mention the command {c}");
        }
    }
}

/// Every page is in `docs --full` and in the llms-full.txt of the site, but those that repeat others in short.
#[test]
fn the_whole_documentation_has_every_page() {
    const REPEAT: [&str; 3] = ["decrypt-viber-db", "export-viber-chats", "viber-mcp-server"];
    let site = include_str!("../.github/workflows/site.yml");
    let listed = site.lines().find_map(|l| l.trim().strip_prefix("for f in index ")).expect("the list of site.yml");
    for lang in ["en", "ru"] {
        let out = Command::new(BIN).args(["docs", "--full", "--lang", lang]).output().unwrap();
        let full = String::from_utf8(out.stdout).unwrap();
        for page in pages(lang) {
            let name = page.trim_end_matches(".md");
            if REPEAT.contains(&name) {
                continue;
            }
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs").join(lang).join(&page);
            let text = std::fs::read_to_string(path).unwrap();
            assert!(full.contains(text.trim_end()), "docs --full --lang {lang} has no {page}");
            assert!(name == "index" || listed.split([' ', ';']).any(|w| w == name), "site.yml does not list {name}");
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

/// The column of the comment of a line of code: the `#` after two or more spaces, in characters.
fn comment_column(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    (2..chars.len()).find(|&i| {
        chars[i] == '#' && chars[i - 1] == ' ' && chars[i - 2] == ' ' && chars[..i].iter().any(|c| !c.is_whitespace())
    })
}

/// In a code block, the comments of consecutive lines start in one column: they were lined up by hand and
/// drift apart when a command is edited.
#[test]
fn comments_in_code_blocks_line_up() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<std::path::PathBuf> = ["en", "ru"]
        .iter()
        .flat_map(|lang| pages(lang).into_iter().map(move |p| root.join("docs").join(lang).join(p)))
        .collect();
    for f in [
        "README.md",
        "README.ru.md",
        "AGENTS.md",
        "llms.txt",
        "llms.ru.txt",
        "skills/viberdb/SKILL.md",
        "npm/viberdb/README.md",
    ] {
        files.push(root.join(f));
    }
    let mut bad = Vec::new();
    for f in &files {
        let text = std::fs::read_to_string(f).unwrap();
        let mut fence = false;
        let mut group: Vec<(usize, usize)> = Vec::new();
        let mut check = |group: &mut Vec<(usize, usize)>| {
            let cols: std::collections::BTreeSet<usize> = group.iter().map(|g| g.1).collect();
            // columns far apart are separate tables of comments, not one that drifted
            if cols.len() > 1 && cols.last().unwrap() - cols.first().unwrap() <= 6 {
                bad.push(format!("{}:{} columns {cols:?}", f.display(), group[0].0));
            }
            group.clear();
        };
        for (n, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") {
                check(&mut group);
                fence = !fence;
                continue;
            }
            match comment_column(line).filter(|_| fence) {
                Some(c) => group.push((n + 1, c)),
                None => check(&mut group),
            }
        }
    }
    assert!(bad.is_empty(), "comments that do not line up:\n{}", bad.join("\n"));
}
