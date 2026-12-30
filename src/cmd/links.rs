//! `links [CHAT]`: the addresses of the history (spec 010 FR-007 - FR-010): those of link messages and every
//! `http://` and `https://` in texts and captions, with the site; never opened (no network).

use std::collections::HashMap;

use clap::{Args, ValueEnum};
use serde_json::{Map, Value};

use super::render::chars;
use super::{Ctx, Status, time_arg};
use crate::base::error::Result;
use crate::base::json::plain;
use crate::history::{DELETED_COLUMNS, Message, Query, ts_local};
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// one chat (id, name, part of the name or phone of a direct chat); without it every chat, newest first
    pub chat: Option<String>,
    /// only links of this sender: a contact (id, name, part of the name, phone) or me
    #[arg(long, value_name = "CONTACT|me")]
    pub from: Option<String>,
    /// from this time: YYYY-MM-DD[ HH:MM], local time
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// up to this time, not included (a date: the days before it)
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// only links to this site and its subdomains (example.com takes www.example.com, m.example.com)
    #[arg(long, value_name = "DOMAIN")]
    pub domain: Option<String>,
    /// only messages deleted in Viber (marked in a backup copy)
    #[arg(long)]
    pub deleted: bool,
    /// a row per site, chat, sender or month (links, first, last) instead of the links
    #[arg(long)]
    pub summary: bool,
    /// what --summary groups by
    #[arg(long, value_enum, value_name = "DIMENSION", default_value = "domain", requires = "summary")]
    pub by: By,
}

/// The dimension of `--summary`.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum By {
    Domain,
    Chat,
    From,
    Month,
}

/// The `http://` and `https://` addresses of a text, in their order, without trailing punctuation.
fn urls_in(text: &str) -> Vec<String> {
    crate::base::url::urls(text).into_iter().map(|r| text[r].to_string()).collect()
}

/// The site of an address: the host in lower case, without `www.`, a user or a port.
fn domain_of(url: &str) -> String {
    let after = url.split_once("://").map_or(url, |(_, r)| r);
    let host = after.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit_once('@').map_or(host, |(_, h)| h);
    let host = host.split(':').next().unwrap_or_default().to_lowercase();
    host.strip_prefix("www.").map(str::to_string).unwrap_or(host)
}

/// Whether `domain` is `site` or one of its subdomains.
fn on_site(domain: &str, site: &str) -> bool {
    let site = site.trim().to_lowercase();
    let site = site.strip_prefix("www.").unwrap_or(&site);
    domain == site || domain.ends_with(&format!(".{site}"))
}

/// The links of a message: the URL of its preview (with the title), then the other addresses of its text.
fn links_of(m: &Message) -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = m.link.iter().cloned().collect();
    for url in urls_in(&plain(&m.text)) {
        if !out.iter().any(|(u, _)| *u == url) {
            out.push((url, Value::Null));
        }
    }
    out
}

fn record(m: &Message, url: &str, title: &Value) -> Row {
    let domain = domain_of(url);
    let mut json = Map::new();
    json.insert("time".into(), Value::from(m.time.clone()));
    json.insert("chat_id".into(), m.chat_id.clone());
    json.insert("chat".into(), Value::from(m.chat.clone()));
    json.insert("sender".into(), Value::from(m.sender.clone()));
    json.insert("url".into(), Value::from(url));
    json.insert("title".into(), title.clone());
    json.insert("domain".into(), Value::from(domain.clone()));
    json.insert("token".into(), m.token.clone());
    json.insert("forwarded".into(), m.forwarded.map_or(Value::Null, Value::Bool));
    if let Some(d) = &m.deleted {
        json.insert("deleted_in_viber".into(), Value::from(d.noticed.clone()));
        json.insert("deleted_for".into(), Value::from(d.scope.clone()));
    }
    let text = format!("{}  {:20}  {:24}  {url}", m.time, chars(&m.sender, 20), chars(&domain, 24));
    Row { json, text }
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let data = &o.data;
    let chat = p.chat.as_deref().filter(|c| !c.is_empty()).map(|c| data.resolve_chat(c)).transpose()?;
    let from = p.from.as_deref().filter(|f| !f.is_empty()).map(|f| data.resolve_author(f)).transpose()?;
    let ids = chat.map(|c| vec![c.id]);
    let q = Query {
        chat_ids: ids.as_deref(),
        since: time_arg(p.since.as_deref())?,
        until: time_arg(p.until.as_deref())?,
        from: from.as_ref(),
        deleted: p.deleted,
        newest_first: ids.is_none(),
        ..Default::default()
    };
    let site = p.domain.as_deref().filter(|d| !d.is_empty());
    let mut groups: HashMap<String, Group> = HashMap::new();
    if !p.summary {
        let every = ["time", "chat_id", "chat", "sender", "url", "title", "domain", "token", "forwarded"];
        sink.columns(&[&every[..], &DELETED_COLUMNS].concat());
    }
    data.messages(&q, |m| {
        for (url, title) in links_of(&m) {
            if site.is_some_and(|s| !on_site(&domain_of(&url), s)) {
                continue;
            }
            if p.summary {
                let (key, head) = head(&m, &url, p.by);
                let ts = m.ts_ms();
                let g = groups.entry(key).or_insert((head, 0, ts, ts));
                g.1 += 1;
                g.2 = g.2.min(ts);
                g.3 = g.3.max(ts);
            } else {
                sink.record(&record(&m, &url, &title))?;
            }
        }
        Ok(())
    })?;
    if p.summary {
        summary(groups, sink)?;
    }
    Ok(Status::Ok)
}

/// The key of a link in the dimension and the first fields of its row.
fn head(m: &Message, url: &str, by: By) -> (String, Map<String, Value>) {
    let mut h = Map::new();
    let key = match by {
        By::Domain => domain_of(url),
        By::Chat => plain(&m.chat_id),
        // two people may have one name
        By::From => m.sender_id.map_or_else(|| m.sender.clone(), |id| id.to_string()),
        By::Month => m.time.chars().take(7).collect(),
    };
    match by {
        By::Domain => h.insert("domain".into(), Value::from(key.clone())),
        By::Chat => {
            h.insert("chat_id".into(), m.chat_id.clone());
            h.insert("chat".into(), Value::from(m.chat.clone()))
        }
        By::From => {
            h.insert("sender".into(), Value::from(m.sender.clone()));
            h.insert("sender_id".into(), m.sender_id.map_or(Value::Null, Value::from))
        }
        By::Month => h.insert("month".into(), Value::from(key.clone())),
    };
    (key, h)
}

/// A row of `--summary`: its first fields, the number of links, the first and the last time (ms).
type Group = (Map<String, Value>, i64, i64, i64);

/// `--summary` (FR-008): a row per value, the most links first.
fn summary(groups: HashMap<String, Group>, sink: &mut dyn Sink) -> Result<()> {
    let mut rows: Vec<(String, Group)> = groups.into_iter().collect();
    rows.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(b.1.3.cmp(&a.1.3)).then(a.0.cmp(&b.0)));
    for (key, (mut json, links, first, last)) in rows {
        let (first, last) = (ts_local(&Value::from(first)), ts_local(&Value::from(last)));
        json.insert("links".into(), Value::from(links));
        json.insert("first".into(), Value::from(first.clone()));
        json.insert("last".into(), Value::from(last.clone()));
        let name = json.get("chat").or_else(|| json.get("sender")).and_then(Value::as_str).map_or(key, str::to_string);
        let text = format!("{links:>6}  {:16}  {:16}  {name}", chars(&first, 16), chars(&last, 16));
        sink.record(&Row { json, text })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_in_a_text() {
        assert_eq!(
            urls_in("see https://example.com/a?b=1, and (http://Foo.org/x). Not ftp://x or https://"),
            ["https://example.com/a?b=1", "http://Foo.org/x"]
        );
        assert_eq!(urls_in("«https://site.ru/путь»"), ["https://site.ru/путь"]);
        assert!(urls_in("no links").is_empty());
    }

    #[test]
    fn sites() {
        assert_eq!(domain_of("https://www.Example.com:8443/a"), "example.com");
        assert_eq!(domain_of("http://user@m.site.org"), "m.site.org");
        assert!(on_site("m.example.com", "example.com") && on_site("example.com", "www.example.com"));
        assert!(!on_site("notexample.com", "example.com"));
    }
}
