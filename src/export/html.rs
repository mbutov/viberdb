//! HTML of the export (spec 003 R3, R4): every text of the conversation goes through `esc`; a page carries a
//! Content-Security-Policy that lets it load only files of the export and run no scripts.

/// The policy of every page: nothing from the network, no scripts; images, video and audio of the export.
const CSP: &str = "default-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self' file:; media-src 'self' file:";

/// Text as HTML: markup characters and quotes escaped.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Text of a message: escaped, line breaks kept, `http(s)://` words as links that open only on a click.
pub fn text(s: &str) -> String {
    let mut out = String::new();
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push_str("<br>");
        }
        for (j, word) in line.split(' ').enumerate() {
            if j > 0 {
                out.push(' ');
            }
            if is_web_link(word) {
                let w = esc(word);
                out.push_str(&format!("<a href=\"{w}\" rel=\"noreferrer noopener\">{w}</a>"));
            } else {
                out.push_str(&esc(word));
            }
        }
    }
    out
}

/// Whether a word is a link a page may show as one: `http://` or `https://` and nothing that ends the
/// attribute.
fn is_web_link(w: &str) -> bool {
    let lower = w.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")) && w.len() > 8 && !w.chars().any(char::is_control)
}

/// A whole page: `css` is the relative path of `style.css`.
pub fn page(title: &str, css: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"generator\" content=\"viberdb {}\">\n\
         <title>{}</title>\n<link rel=\"stylesheet\" href=\"{css}\">\n</head>\n<body>\n{body}\n</body></html>\n",
        env!("CARGO_PKG_VERSION"),
        esc(title)
    )
}

/// The style of every page (`DIR/style.css`).
pub const STYLE: &str = r#"body { font: 15px/1.45 system-ui, sans-serif; margin: 0 auto; max-width: 52rem; padding: 1rem;
  background: #f4f2fa; color: #1d1b26; }
a { color: #5b3fc4; }
h1 { font-size: 1.4rem; margin: .2rem 0 1rem; }
nav { margin: .5rem 0 1rem; display: flex; gap: 1rem; flex-wrap: wrap; }
.chats, .months { list-style: none; padding: 0; }
.chats li, .months li { padding: .4rem 0; border-bottom: 1px solid #ddd8ee; display: flex; gap: .6rem; align-items: center; }
.ava { width: 2.4rem; height: 2.4rem; border-radius: 50%; object-fit: cover; background: #cfc5f3; color: #3b2a85;
  display: inline-flex; align-items: center; justify-content: center; font-weight: 600; flex: none; }
.muted { color: #6d6880; font-size: .85rem; }
.day { text-align: center; color: #6d6880; font-size: .85rem; margin: 1rem 0 .5rem; }
.m { background: #fff; border-radius: .8rem; padding: .45rem .7rem; margin: .35rem 0; max-width: 80%;
  box-shadow: 0 1px 1px rgba(0,0,0,.06); overflow-wrap: anywhere; }
.m.out { background: #e6defc; margin-left: auto; }
.m .h { font-size: .8rem; color: #6d6880; }
.m .a { font-weight: 600; color: #4a37a0; }
.m .q { border-left: 3px solid #a996ee; padding-left: .5rem; margin: .25rem 0; color: #4d4860; font-size: .9rem; }
.m img, .m video { max-width: 100%; max-height: 24rem; border-radius: .5rem; display: block; margin: .3rem 0; }
.m .r { font-size: .8rem; color: #6d6880; margin-top: .2rem; }
.mark { font-size: .75rem; background: #ece8f7; border-radius: .3rem; padding: 0 .3rem; margin-left: .3rem; }
.mark.del { background: #fbe1e1; color: #8a1f1f; }
.e { text-align: center; color: #6d6880; font-size: .85rem; margin: .4rem 0; }
table.details td { padding: .1rem .8rem .1rem 0; vertical-align: top; }
@media (prefers-color-scheme: dark) {
  body { background: #17151f; color: #e8e5f2; }
  a { color: #b9a6ff; }
  .m { background: #24212f; box-shadow: none; }
  .m.out { background: #352c5c; }
  .m .a { color: #c9bbff; }
  .m .q { color: #c3bdd6; }
  .mark { background: #322d44; }
  .mark.del { background: #4a2228; color: #ffc9c9; }
  .chats li, .months li { border-color: #2f2b3d; }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_is_text() {
        assert_eq!(
            esc(r#"<script>alert("x")</script> & 'y'"#),
            "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;y&#39;"
        );
        let t = text("<img src=x onerror=alert(1)>\njavascript:alert(1) https://example.org/a?b=1&c=\"2\"");
        assert!(!t.contains("<img") && !t.contains("href=\"javascript"), "{t}");
        assert!(t.contains("<br>"));
        assert!(
            t.contains("<a href=\"https://example.org/a?b=1&amp;c=&quot;2&quot;\" rel=\"noreferrer noopener\">"),
            "{t}"
        );
    }

    #[test]
    fn a_page_has_the_policy_and_no_scripts() {
        let p = page("<b>chat</b>", "../style.css", "<p>x</p>");
        assert!(p.contains("Content-Security-Policy") && p.contains("default-src 'none'"));
        assert!(p.contains("<title>&lt;b&gt;chat&lt;/b&gt;</title>"));
        assert!(!p.contains("<script"));
    }
}
