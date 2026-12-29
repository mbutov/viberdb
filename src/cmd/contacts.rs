//! `contacts`: ids, phones, names, the name in Viber, the birthday, whether in the address book; the choice of
//! `--id`, `--grep`, `--chat`, `--with-messages`; `-o FILE` writes them as vCard or CSV (spec 006).

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use clap::{Args, ValueEnum};
use serde_json::Value;

use super::ctx::Origin;
use super::{Ctx, Status, contacts_file};
use crate::base::error::{Result, fail};
use crate::history::{Contact, Data, Grep, Query};
use crate::out::{Row, Sink};

#[derive(Args, Default)]
pub struct Params {
    /// only the contact with this id (the `id` of a record, `contact_id` of `members` and `calls`)
    #[arg(long)]
    pub id: Option<i64>,
    /// the name, the name in Viber or the phone (in any form) contains TEXT
    #[arg(long, value_name = "TEXT")]
    pub grep: Option<String>,
    /// only the members of this chat (id, name, part of the name or phone of a direct chat)
    #[arg(long)]
    pub chat: Option<String>,
    /// only people the owner has messages with: they wrote, or a direct chat with them has messages
    #[arg(long)]
    pub with_messages: bool,
    /// write the contacts into FILE (.vcf: vCard, .csv: CSV) instead of printing them; a summary is printed
    #[arg(short = 'o', long = "output", value_name = "FILE")]
    pub output: Option<String>,
    /// the format of FILE when its extension does not say
    #[arg(long = "as", value_enum, requires = "output")]
    pub file_format: Option<FileFormat>,
    /// with -o: every contact Viber knows, not only those of the address book
    #[arg(long, requires = "output")]
    pub all_known: bool,
    /// with -o to vCard: the photos of the contacts found in the profile or the backup copy
    #[arg(long, requires = "output")]
    pub photos: bool,
    /// with -o: replace FILE also when it is not a vCard or CSV file
    #[arg(long, requires = "output")]
    pub force: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FileFormat {
    Vcard,
    Csv,
}

/// The contacts the choice takes (FR-006), sorted by name; all of them must hold.
fn chosen(data: &Data, p: &Params) -> Result<Vec<Contact>> {
    let grep = p.grep.as_deref().filter(|g| !g.is_empty()).map(Grep::new);
    let members: Option<HashSet<i64>> = match p.chat.as_deref().filter(|c| !c.is_empty()) {
        Some(c) => Some(data.resolve_chat(c)?.others.into_iter().collect()),
        None => None,
    };
    let talked = if p.with_messages { Some(with_messages(data)?) } else { None };
    let mut contacts: Vec<Contact> = data
        .contacts
        .iter()
        .filter(|c| !(c.name.is_empty() && c.phone.is_empty()))
        .filter(|c| p.id.is_none_or(|id| c.id == id))
        .filter(|c| grep.as_ref().is_none_or(|g| c.grep(g).is_some()))
        .filter(|c| members.as_ref().is_none_or(|m| m.contains(&c.id)))
        .filter(|c| talked.as_ref().is_none_or(|t| t.contains(&c.id)))
        .cloned()
        .collect();
    contacts.sort_by_key(|c| c.name.to_lowercase());
    Ok(contacts)
}

/// The people the owner has messages with: the authors of incoming messages and the other person of every
/// direct chat with messages.
fn with_messages(data: &Data) -> Result<HashSet<i64>> {
    let mut out: HashSet<i64> = data
        .chats()?
        .iter()
        .filter(|c| c.kind == "direct" && c.messages > 0)
        .flat_map(|c| c.others.iter().copied())
        .collect();
    data.messages(&Query::default(), |m| {
        if !m.outgoing
            && let Some(id) = m.sender_id
        {
            out.insert(id);
        }
        Ok(())
    })?;
    Ok(out)
}

pub fn run(ctx: &Ctx, p: &Params, sink: &mut dyn Sink) -> Result<Status> {
    if p.output.as_deref() == Some("-") {
        return fail("contacts -o writes a file, not stdout: give a file name (.vcf or .csv)");
    }
    let o = ctx.open(sink)?;
    let contacts = chosen(&o.data, p)?;
    let extras = o.data.contact_extras()?;
    if let Some(out) = p.output.as_deref() {
        let photos = p.photos.then(|| photo_dir(&o.origin));
        let profile = match &o.origin {
            Origin::Live(l) => Some(l.profile.path.clone()),
            _ => None,
        };
        let written = contacts_file::write(
            &o.data,
            (&contacts, &extras),
            &contacts_file::Target { path: out, format: p.file_format, force: p.force, profile: profile.as_deref() },
            (p.all_known, photos.as_ref()),
        )?;
        for w in &written.warnings {
            sink.note(w);
        }
        sink.record(&Row { json: written.record(), text: written.text() })?;
        return Ok(Status::Ok);
    }
    let grep = p.grep.as_deref().filter(|g| !g.is_empty()).map(Grep::new);
    for c in contacts {
        let phone = o.data.shown_phone(&c);
        let mut text = format!("{:>6}  {:16}  {}", c.id, phone.unwrap_or_default(), c.name);
        let mut json = c.json(phone);
        let extra = extras.get(&c.id).cloned().unwrap_or_default();
        json.insert("client_name".into(), Value::from(c.client_name.clone()));
        json.insert("birthday".into(), Value::from(extra.birthday));
        json.insert("in_address_book".into(), Value::Bool(c.in_book()));
        if let Some(m) = grep.as_ref().and_then(|g| c.grep(g)) {
            text += &format!("  [{m}]");
            json.insert("match".into(), m.into());
        }
        sink.record(&Row { json, text })?;
    }
    Ok(Status::Ok)
}

/// The file `contacts -o` would write, for a download of the web interface (spec 022 User Story 12), and the
/// name of the contact of `--id`; None when no contact goes into it.
pub fn download(
    ctx: &Ctx,
    p: &Params,
    format: FileFormat,
    sink: &mut dyn Sink,
) -> Result<Option<(String, Option<String>)>> {
    let o = ctx.open(sink)?;
    let contacts = chosen(&o.data, p)?;
    let extras = o.data.contact_extras()?;
    let photos = p.photos.then(|| photo_dir(&o.origin));
    let made = contacts_file::content(&o.data, (&contacts, &extras), format, (p.all_known, photos.as_ref()));
    let name = p.id.and_then(|_| contacts.first()).map(|c| c.name.clone());
    Ok((made.contacts > 0).then_some((made.text, name)))
}

/// Where the photos of contacts are: the avatars of the profile, or those a backup copy stored (spec 002
/// FR-028), by contact id; none for a plain copy.
fn photo_dir(origin: &Origin) -> contacts_file::Photos {
    match origin {
        Origin::Live(l) => contacts_file::Photos::Dir(l.account.dir.join("Avatars")),
        Origin::Backup { dir, entry } => {
            let mut by_contact: HashMap<i64, PathBuf> = HashMap::new();
            for f in entry.files.iter().filter(|f| f.kind == "avatar") {
                if let Some(id) = f.key.strip_prefix("contact-").and_then(|i| i.parse::<i64>().ok()) {
                    // the latest file of a contact (the manifest keeps them in the order they came)
                    by_contact.insert(id, crate::backup::manifest::path_in(dir, &f.path));
                }
            }
            contacts_file::Photos::ByContact(by_contact)
        }
        Origin::Plain => contacts_file::Photos::ByContact(HashMap::new()),
    }
}
