//! The web addresses in a text people wrote.

use std::ops::Range;

/// Where the `http://` and `https://` addresses of a text are, in their order, without the punctuation of the
/// sentence around them.
pub fn urls(text: &str) -> Vec<Range<usize>> {
    // ASCII only: the places stay those of `text`
    let low = text.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(i) = ["http://", "https://"].iter().filter_map(|p| low[at..].find(p)).min().map(|i| at + i) {
        let tail = &text[i..];
        let end =
            tail.find(|c: char| c.is_whitespace() || c.is_control() || "<>\"'«»".contains(c)).unwrap_or(tail.len());
        let url = trimmed(&tail[..end]);
        if url.len() > url.find("://").map_or(0, |p| p + 3) {
            out.push(i..i + url.len());
        }
        at = i + end;
    }
    out
}

/// An address without the punctuation after it; a closing bracket stays when the address opened it (`Rust_(language)`).
fn trimmed(url: &str) -> &str {
    let mut u = url;
    while let Some(last) = u.chars().next_back() {
        let open = match last {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ if ".,;:!?".contains(last) => last,
            _ => break,
        };
        if open != last && u.matches(open).count() >= u.matches(last).count() {
            break;
        }
        u = &u[..u.len() - last.len_utf8()];
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_without_the_punctuation_around() {
        let of = |s: &'static str| urls(s).into_iter().map(|r| &s[r]).collect::<Vec<_>>();
        assert_eq!(of("see https://a.b/c, http://d.e/f."), ["https://a.b/c", "http://d.e/f"]);
        assert_eq!(
            of("(https://en.wikipedia.org/wiki/Rust_(language))"),
            ["https://en.wikipedia.org/wiki/Rust_(language)"]
        );
        assert_eq!(of("(https://a.b/c)."), ["https://a.b/c"]);
        assert_eq!(of("Привет HTTPS://A.b/x?y=[1]!"), ["HTTPS://A.b/x?y=[1]"]);
        assert_eq!(of("«http://a.b» https:// http://"), ["http://a.b"]);
        assert_eq!(of("no address"), Vec::<&str>::new());
    }
}
