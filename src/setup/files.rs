//! The files the binary carries, by their path in the repository: `llms.txt`, `llms.ru.txt`,
//! `docs/en/*.md` and `docs/ru/*.md` (build.rs makes the table).
//!
//! The rest of the program reaches them only through `text`. Each file is a string
//! constant in the binary now; an archive unpacked on demand can replace the table without a change
//! in the callers, which is why `text` returns a `Cow`.

use std::borrow::Cow;

/// (path, text), in the order of build.rs.
const FILES: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The text of the carried file `path` ("docs/ru/schema.md"), None when the binary has no such file.
pub fn text(path: &str) -> Option<Cow<'static, str>> {
    FILES.iter().find(|(p, _)| *p == path).map(|(_, t)| Cow::Borrowed(*t))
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
    }
}
