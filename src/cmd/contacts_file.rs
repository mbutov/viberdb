//! `contacts -o FILE` (spec 006): the contacts as vCard 3.0 cards or a CSV table, written into a new private
//! file that then replaces FILE; never inside the Viber profile; another kind of file only with `--force`.

use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::{Map, Value};

use super::contacts::FileFormat;
use crate::base::error::{IoContext, Result, fail};
use crate::base::paths::{abspath, show};
use crate::history::{Contact, Data, Extras};

/// Where the photos of contacts are (FR-007, FR-014).
pub enum Photos {
    /// the `Avatars` directory of the account: the file named by `Contact.DownloadID`
    Dir(PathBuf),
    /// the avatars a backup copy stored, by contact id
    ByContact(HashMap<i64, PathBuf>),
}

/// The file to write.
pub struct Target<'a> {
    pub path: &'a str,
    pub format: Option<FileFormat>,
    pub force: bool,
    /// the Viber profile, which FILE must not be in
    pub profile: Option<&'a Path>,
}

/// What was written (FR-009).
pub struct Written {
    path: PathBuf,
    format: FileFormat,
    contacts: usize,
    skipped_no_phone: usize,
    no_photo: usize,
    bytes: u64,
    pub warnings: Vec<String>,
}

impl Written {
    pub fn record(&self) -> Map<String, Value> {
        let mut d = Map::new();
        d.insert("path".into(), Value::from(show(&self.path)));
        d.insert("format".into(), Value::from(name(self.format)));
        d.insert("contacts".into(), Value::from(self.contacts));
        d.insert("skipped_no_phone".into(), Value::from(self.skipped_no_phone));
        d.insert("no_photo".into(), Value::from(self.no_photo));
        d.insert("bytes".into(), Value::from(self.bytes));
        d
    }

    pub fn text(&self) -> String {
        format!(
            "{}: {} contacts ({}), {} without a phone left out, {} without a photo, {} bytes",
            show(&self.path),
            self.contacts,
            name(self.format),
            self.skipped_no_phone,
            self.no_photo,
            self.bytes
        )
    }
}

fn name(f: FileFormat) -> &'static str {
    match f {
        FileFormat::Vcard => "vcard",
        FileFormat::Csv => "csv",
    }
}

/// The header of the CSV table (FR-003).
const CSV_HEADER: &str = "id;name;client_name;phone;birthday;in_address_book";

/// The format by `--as`, else by the extension (FR-004).
fn format_of(path: &Path, given: Option<FileFormat>) -> Result<FileFormat> {
    if let Some(f) = given {
        return Ok(f);
    }
    match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
        Some("vcf" | "vcard") => Ok(FileFormat::Vcard),
        Some("csv") => Ok(FileFormat::Csv),
        _ => fail(format!(
            "{}: the extension says no format; name it .vcf or .csv, or give --as vcard|csv",
            path.display()
        )),
    }
}

/// Whether an existing file is one viberdb writes in this format (FR-008): a vCard file starts with
/// `BEGIN:VCARD`, a CSV file with the header of the table.
fn same_kind(path: &Path, format: FileFormat) -> bool {
    let Ok(bytes) = fs::read(path) else { return false };
    let text = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]);
    let text = text.trim_start_matches('\u{feff}');
    match format {
        FileFormat::Vcard => text.to_ascii_uppercase().starts_with("BEGIN:VCARD") || text.is_empty(),
        FileFormat::Csv => text.starts_with(CSV_HEADER) || text.is_empty(),
    }
}

/// FILE checked (FR-008): not inside the profile (whatever `--force` says), and an existing file of another
/// kind only with `--force`.
fn check(t: &Target<'_>, path: &Path, format: FileFormat) -> Result<()> {
    if let Some(profile) = t.profile {
        let real = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let parent = path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        if real(&parent).starts_with(real(profile)) || path.starts_with(profile) {
            return fail(format!(
                "{} is inside the Viber profile {}: viberdb never writes there",
                path.display(),
                profile.display()
            ));
        }
    }
    if path.is_dir() {
        return fail(format!("{} is a directory", path.display()));
    }
    if path.exists() && !t.force && !same_kind(path, format) {
        return fail(format!(
            "{} exists and is not a {} file viberdb wrote; pass --force to replace it",
            path.display(),
            name(format)
        ));
    }
    Ok(())
}

/// Text from the database as data (FR-010): no control characters, no marks that turn the direction of text.
fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// A value of vCard 3.0: `\`, `,`, `;` escaped (a newline cannot remain after `clean`).
fn vcard_escape(s: &str) -> String {
    clean(s).replace('\\', "\\\\").replace(',', "\\,").replace(';', "\\;")
}

/// A line of vCard folded at 75 octets, on character boundaries, with CRLF (RFC 2426).
fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        let n = c.len_utf8();
        if width + n > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += n;
    }
    out.push_str("\r\n");
}

/// A phone in the international format: `+` and the digits.
fn international(phone: &str) -> String {
    let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() { String::new() } else { format!("+{digits}") }
}

/// A card identifier that stays the same for the contact of the account between runs (FR-002): a UUID made
/// from the account and the phone (else the contact id); the MID is not written.
fn uid(account: &str, c: &Contact) -> String {
    use sha2::{Digest, Sha256};
    let who = if c.phone.is_empty() { format!("id:{}", c.id) } else { international(&c.phone) };
    let h = crate::base::hash::hex(&Sha256::digest(format!("viberdb:{account}:{who}").as_bytes()));
    format!("urn:uuid:{}-{}-5{}-{}-{}", &h[..8], &h[8..12], &h[13..16], &h[16..20], &h[20..32])
}

/// The photo of a contact, if it is found.
fn photo(photos: &Photos, c: &Contact, extra: &Extras) -> Option<Vec<u8>> {
    let path = match photos {
        Photos::Dir(dir) => {
            (!extra.avatar.is_empty() && !extra.avatar.contains(['/', '\\'])).then(|| dir.join(&extra.avatar))?
        }
        Photos::ByContact(map) => map.get(&c.id)?.clone(),
    };
    fs::read(path).ok().filter(|b| !b.is_empty())
}

/// The cards of the contacts; (text, written, without a phone, without a photo).
fn vcards(
    data: &Data,
    contacts: &[&Contact],
    extras: &HashMap<i64, Extras>,
    photos: Option<&Photos>,
) -> (String, usize, usize, usize) {
    let account = data.contact(data.self_id).map(|c| international(&c.phone)).unwrap_or_default();
    let (mut out, mut written, mut no_phone, mut no_photo) = (String::new(), 0, 0, 0);
    for c in contacts {
        let phone = data.shown_phone(c).map(international).unwrap_or_default();
        if phone.is_empty() {
            no_phone += 1;
            continue;
        }
        let extra = extras.get(&c.id).cloned().unwrap_or_default();
        let name = if c.name.is_empty() { phone.clone() } else { c.name.clone() };
        fold("BEGIN:VCARD", &mut out);
        fold("VERSION:3.0", &mut out);
        fold(&format!("FN:{}", vcard_escape(&name)), &mut out);
        fold(&format!("N:;{};;;", vcard_escape(&name)), &mut out);
        if !c.client_name.is_empty() && clean(&c.client_name) != clean(&name) {
            fold(&format!("NICKNAME:{}", vcard_escape(&c.client_name)), &mut out);
        }
        fold(&format!("TEL;TYPE=CELL:{phone}"), &mut out);
        if !extra.birthday.is_empty() {
            fold(&format!("BDAY:{}", extra.birthday), &mut out);
        }
        fold("CATEGORIES:Viber", &mut out);
        if let Some(p) = photos {
            match photo(p, c, &extra) {
                Some(bytes) => {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                    fold(&format!("PHOTO;ENCODING=b;TYPE=JPEG:{b64}"), &mut out);
                }
                None => no_photo += 1,
            }
        }
        fold(&format!("UID:{}", uid(&account, c)), &mut out);
        fold("END:VCARD", &mut out);
        written += 1;
    }
    (out, written, no_phone, no_photo)
}

/// A field of the CSV table: quoted when it has `;`, `"` or a line break (it cannot after `clean`), `"`
/// doubled; a leading `=`, `+`, `-`, `@` gets a `'` so that a spreadsheet does not run it as a formula.
fn csv_field(s: &str) -> String {
    let mut v = clean(s);
    if v.starts_with(['=', '+', '-', '@']) && !v.chars().skip(1).all(|c| c.is_ascii_digit()) {
        v.insert(0, '\'');
    }
    if v.contains([';', '"']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v }
}

/// The table: UTF-8 with a BOM and `;` between fields (Excel opens it with a double click in the locales that
/// use `;`, LibreOffice asks once), CRLF.
fn csv(data: &Data, contacts: &[&Contact], extras: &HashMap<i64, Extras>) -> (String, usize) {
    let mut out = format!("\u{feff}{CSV_HEADER}\r\n");
    for c in contacts {
        let extra = extras.get(&c.id).cloned().unwrap_or_default();
        let phone = data.shown_phone(c).map(international).unwrap_or_default();
        let row = [
            c.id.to_string(),
            csv_field(&c.book_name),
            csv_field(&c.client_name),
            phone,
            extra.birthday,
            c.in_book().to_string(),
        ];
        out.push_str(&row.join(";"));
        out.push_str("\r\n");
    }
    (out, contacts.len())
}

/// The text of a file of contacts and what is in it.
pub struct Content {
    pub text: String,
    pub contacts: usize,
    skipped_no_phone: usize,
    no_photo: usize,
}

/// The file of the contacts (`all_known`: every one, else those of the address book, FR-005); the owner only when
/// the choice is them alone.
pub fn content(
    data: &Data,
    (contacts, extras): (&[Contact], &HashMap<i64, Extras>),
    format: FileFormat,
    (all_known, photos): (bool, Option<&Photos>),
) -> Content {
    let alone = contacts.len() == 1;
    let chosen: Vec<&Contact> =
        contacts.iter().filter(|c| all_known || c.in_book()).filter(|c| alone || c.id != data.self_id).collect();
    let (text, contacts, skipped_no_phone, no_photo) = match format {
        FileFormat::Vcard => vcards(data, &chosen, extras, photos),
        FileFormat::Csv => {
            let (t, n) = csv(data, &chosen, extras);
            (t, n, 0, 0)
        }
    };
    Content { text, contacts, skipped_no_phone, no_photo }
}

/// Writes the contacts into the target (see `content`).
pub fn write(
    data: &Data,
    (contacts, extras): (&[Contact], &HashMap<i64, Extras>),
    t: &Target<'_>,
    (all_known, photos): (bool, Option<&Photos>),
) -> Result<Written> {
    let path = abspath(PathBuf::from(t.path));
    let format = format_of(&path, t.format)?;
    check(t, &path, format)?;
    let mut warnings = Vec::new();
    if photos.is_some() && format == FileFormat::Csv {
        warnings.push("viberdb: --photos goes only into vCard; the CSV table has no photos".to_string());
    }
    let Content { text, contacts, skipped_no_phone, no_photo } =
        content(data, (contacts, extras), format, (all_known, photos));
    let dir = path.parent().map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    let part = dir.join(format!(".{}.viberdb-part", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()));
    {
        let mut f = fs::File::create(&part).at(&part)?;
        crate::base::paths::chmod(&part, 0o600).at(&part)?;
        f.write_all(text.as_bytes()).at(&part)?;
        f.sync_all().at(&part)?;
    }
    fs::rename(&part, &path).at(&path)?;
    Ok(Written { path, format, contacts, skipped_no_phone, no_photo, bytes: text.len() as u64, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_data() {
        assert_eq!(vcard_escape("A;B,C\\D"), "A\\;B\\,C\\\\D");
        assert_eq!(clean("Bob\r\nEND:VCARD\u{202e}x"), "BobEND:VCARDx", "no line, no turn of direction");
        assert_eq!(csv_field("=cmd()"), "'=cmd()");
        assert_eq!(csv_field("+375 29"), "'+375 29");
        assert_eq!(csv_field("a;\"b\""), "\"a;\"\"b\"\"\"");
        assert_eq!(international("+375 (29) 123-45-67"), "+375291234567");
    }

    #[test]
    fn lines_fold_at_75_octets() {
        let mut out = String::new();
        fold(&format!("FN:{}", "я".repeat(60)), &mut out);
        assert!(out.split("\r\n").all(|l| l.len() <= 75), "{out}");
        assert_eq!(out.replace("\r\n ", ""), format!("FN:{}\r\n", "я".repeat(60)));
    }
}
