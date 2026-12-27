//! The files the binary carries, by their path in the repository: `llms.txt`, `llms.ru.txt`, the skill, the
//! pages `docs/en/*.md` and `docs/ru/*.md`, the icons of the site and the pages of the web interface (build.rs
//! lists them).
//!
//! The rest of the program reaches them only through `text`. They are one compressed archive in the binary
//! (build-support/archive.rs), unpacked on the first use of a file and kept for the life of the process.

use std::borrow::Cow;
use std::sync::OnceLock;

#[path = "../../build-support/archive.rs"]
mod archive;

/// The archive build.rs packed.
const ARCHIVE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/files.bin"));

/// (path, content), in the order of build.rs.
fn files() -> &'static [(String, Vec<u8>)] {
    static FILES: OnceLock<Vec<(String, Vec<u8>)>> = OnceLock::new();
    FILES.get_or_init(|| archive::unpack(ARCHIVE).unwrap_or_default())
}

/// The bytes of the carried file `path` ("mcpb/icon.png"), None when the binary has no such file.
pub fn bytes(path: &str) -> Option<&'static [u8]> {
    files().iter().find(|(p, _)| p == path).map(|(_, b)| b.as_slice())
}

/// The text of the carried file `path` ("docs/ru/schema.md"), None when the binary has no such file or it is
/// not UTF-8.
pub fn text(path: &str) -> Option<Cow<'static, str>> {
    bytes(path).and_then(|b| std::str::from_utf8(b).ok()).map(Cow::Borrowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_by_their_path() {
        assert!(text("llms.txt").unwrap().starts_with("# viberdb"));
        assert!(text("docs/ru/schema.md").is_some_and(|t| !t.is_empty()));
        assert!(text("docs/xx/schema.md").is_none());
        for p in ["llms.txt", "llms.ru.txt", "docs/en/index.md", "docs/ru/index.md", "docs/en/versions.md"] {
            assert!(text(p).is_some(), "{p}");
        }
        for p in ["src/web/assets/index.html", "src/web/assets/app.js", "docs/en/assets/favicon.svg"] {
            assert!(text(p).is_some(), "{p}");
        }
        assert_eq!(text("llms.txt").unwrap(), include_str!("../../llms.txt"), "unpacked as it was");
        assert!(bytes("mcpb/icon.png").is_some_and(|b| b.starts_with(b"\x89PNG")), "a binary file too");
    }
}
