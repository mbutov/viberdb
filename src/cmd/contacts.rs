//! `contacts`: ids, phones, names.

use clap::Args;

use super::{Ctx, Status};
use crate::base::error::Result;
use crate::history::Grep;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    /// the name, the name in Viber or the phone (in any form) contains TEXT
    #[arg(long, value_name = "TEXT")]
    pub grep: Option<String>,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.open(sink)?;
    let mut contacts = o.data.contacts.clone();
    contacts.sort_by_key(|c| c.name.to_lowercase());
    let grep = p.grep.as_deref().filter(|g| !g.is_empty()).map(Grep::new);
    for c in contacts {
        let matched = match &grep {
            Some(g) => match c.grep(g) {
                Some(m) => Some(m),
                None => continue,
            },
            None => None,
        };
        if c.name.is_empty() && c.phone.is_empty() {
            continue;
        }
        let phone = o.data.shown_phone(&c);
        let mut text = format!("{:>6}  {:16}  {}", c.id, phone.unwrap_or_default(), c.name);
        let mut json = c.json(phone);
        if let Some(m) = matched {
            text += &format!("  [{m}]");
            json.insert("match".into(), m.into());
        }
        sink.record(&Row { json, text })?;
    }
    Ok(Status::Ok)
}
