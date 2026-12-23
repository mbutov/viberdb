//! `contacts`: ids, phones, names.

use clap::Args;

use super::{Ctx, Status, grep_hit};
use crate::base::error::Result;
use crate::out::{Row, Sink};

#[derive(Args)]
pub struct Params {
    #[arg(long, value_name = "TEXT")]
    pub grep: Option<String>,
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    let o = ctx.source.open(sink)?;
    let mut contacts = o.data.contacts.clone();
    contacts.sort_by_key(|c| c.name.to_lowercase());
    for c in contacts {
        if let Some(g) = p.grep.as_deref().filter(|g| !g.is_empty())
            && !grep_hit(g, &c.name, [c.phone.as_str()])
        {
            continue;
        }
        if c.name.is_empty() && c.phone.is_empty() {
            continue;
        }
        let text = format!("{:>6}  {:16}  {}", c.id, c.phone, c.name);
        sink.record(&Row { json: c.to_json(), text })?;
    }
    Ok(Status::Ok)
}
