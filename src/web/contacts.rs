//! `GET /contacts.vcf`, `GET /contacts.csv` (spec 022 User Story 12): the file `contacts -o` writes, as a download.

use super::Server;
use super::export::file_name;
use super::files::{disposition, page};
use super::http::{Request, Response};
use crate::cmd::contacts::{self, FileFormat, Params};

/// The contacts of the address book, with `all=1` everyone Viber knows; `grep` as of the command; `id`: this one
/// person, whether in the address book or not; `photos=1`: with their photos (vCard).
pub fn download(server: &Server, req: &Request, format: FileFormat) -> Response {
    let value = |k: &str| req.query.get(k).filter(|v| !v.is_empty());
    let on = |k: &str| value(k).is_some_and(|v| v == "1");
    let id = match value("id").map(|v| v.parse::<i64>()) {
        Some(Err(_)) => return Response::text(400, "the id must be a number"),
        id => id.and_then(Result::ok),
    };
    let params = Params {
        id,
        grep: value("grep").cloned(),
        all_known: on("all") || id.is_some(),
        photos: on("photos"),
        ..Params::default()
    };
    let (ext, kind) = match format {
        FileFormat::Vcard => ("vcf", "text/vcard; charset=utf-8"),
        FileFormat::Csv => ("csv", "text/csv; charset=utf-8"),
    };
    match contacts::download(&server.ctx(), &params, format, &mut page()) {
        Ok(Some((text, name))) => {
            let name = name.filter(|n| !n.is_empty()).map_or_else(|| "contacts".into(), |n| file_name(&n));
            Response::new(200, kind, text).with("Content-Disposition", &disposition(false, &format!("{name}.{ext}")))
        }
        Ok(None) => Response::text(404, "no contact to write"),
        Err(e) => Response::text(500, &e.to_string()),
    }
}
