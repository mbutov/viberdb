//! The JS of the web interface: `node --test` on tests/web-js (the modules of src/web/assets as they are, with a
//! small DOM and server written by hand; no npm packages). Without node there is nothing to run; the runners of
//! GitHub have it, so there it must be.

use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
#[allow(clippy::print_stderr, reason = "says why nothing was tested")]
fn the_pages_work() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("web-js");
    let version = Command::new("node").arg("--version").output().ok().filter(|o| o.status.success());
    let Some(version) = version else {
        assert!(
            std::env::var_os("GITHUB_ACTIONS").is_none(),
            "the runner has no node: the JS of the pages is not tested"
        );
        eprintln!("skipped: no node in PATH, the JS of the web interface is not tested");
        return;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(".test.mjs"))
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no tests in {}", dir.display());
    let out = Command::new("node").arg("--test").args(&files).env_remove("NODE_OPTIONS").output().unwrap();
    assert!(
        out.status.success(),
        "node {}\n{}{}",
        String::from_utf8_lossy(&version.stdout).trim(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
