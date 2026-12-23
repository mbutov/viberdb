//! `docs [TOPIC] [--full] [--section TITLE]`: the documentation for agents from the binary.

use clap::Args;

use super::Status;
use crate::base::error::{Result, fail};
use crate::out::Sink;
use crate::setup::bundle;

#[derive(Args)]
pub struct Params {
    /// schema: the documentation of the database in full (tables, codes, query samples, Viber versions)
    #[arg(value_name = "TOPIC", value_parser = ["schema"], conflicts_with_all = ["full", "section"])]
    pub topic: Option<String>,
    /// the whole documentation (llms-full.txt)
    #[arg(long)]
    pub full: bool,
    /// only the section of the whole documentation whose heading contains TITLE (for example "Search")
    #[arg(long, value_name = "TITLE", conflicts_with = "full")]
    pub section: Option<String>,
}

pub fn run(p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let text = match (p.topic.as_deref(), p.section.as_deref().filter(|s| !s.trim().is_empty())) {
        (Some(_), _) => bundle::SCHEMA.trim_end().to_string(),
        (None, Some(title)) => section(bundle::LLMS_FULL, title)?,
        (None, None) => if p.full { bundle::LLMS_FULL } else { bundle::LLMS }.trim_end().to_string(),
    };
    sink.line(&text)?;
    Ok(Status::Ok)
}

/// The level of a Markdown heading line (`## X` -> 2), None for other lines.
fn level(line: &str) -> Option<usize> {
    let n = line.chars().take_while(|&c| c == '#').count();
    (n > 0 && line[n..].starts_with(' ')).then_some(n)
}

/// The section whose heading contains `title` (any case): its heading and the lines up to the next heading
/// of the same or a higher level; code blocks are not looked at for headings.
fn section(text: &str, title: &str) -> Result<String> {
    let want = title.trim().to_lowercase();
    let mut in_code = false;
    let mut out: Vec<&str> = Vec::new();
    let mut taken: Option<usize> = None;
    let mut headings: Vec<&str> = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_code = !in_code;
        }
        let heading = if in_code { None } else { level(line) };
        if let Some(n) = heading {
            headings.push(line);
            match taken {
                Some(top) if n <= top => break,
                None if line[n..].to_lowercase().contains(&want) => taken = Some(n),
                _ => {}
            }
        }
        if taken.is_some() {
            out.push(line);
        }
    }
    if out.is_empty() {
        return fail(format!("no section matches '{title}'; sections:\n{}", headings.join("\n")));
    }
    Ok(out.join("\n").trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_up_to_the_next_heading_of_its_level() {
        let text = "# A\nintro\n## Search\none\n```\n# not a heading\n```\n### Sub\ntwo\n## Next\nthree\n";
        assert_eq!(section(text, "search").unwrap(), "## Search\none\n```\n# not a heading\n```\n### Sub\ntwo");
        assert_eq!(section(text, "NEXT").unwrap(), "## Next\nthree");
        let err = section(text, "nothing").unwrap_err().to_string();
        assert!(err.contains("no section") && err.contains("## Search"), "{err}");
    }

    #[test]
    fn the_bundled_documentation_has_the_schema() {
        assert!(section(bundle::LLMS_FULL, "Message types").unwrap().contains("| 72 |"));
        assert!(section(bundle::SCHEMA, "Tables of schema 69").unwrap().contains("### Events"));
    }
}
