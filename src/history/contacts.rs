//! Contacts: names, phones, `--grep` (spec 005 FR-001 - FR-003), a contact by id, name or phone.

use serde_json::{Map, Value};

use super::Data;
use super::fold::fold;
use super::message::Author;
use super::phone::PhoneQuery;
use crate::base::error::{Result, fail};

#[derive(Clone, Debug)]
pub struct Contact {
    pub id: i64,
    /// as shown: the name of the address book, else the name in Viber
    pub name: String,
    pub phone: String,
    /// `Contact.Name`: the name of the owner's address book
    pub book_name: String,
    /// `Contact.ClientName`: the name the person gave in Viber
    pub client_name: String,
}

impl Contact {
    /// The record of `contacts`; `phone` as shown (`Data::shown_phone`), null when hidden.
    pub fn json(&self, phone: Option<&str>) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("id".into(), Value::from(self.id));
        m.insert("name".into(), Value::from(self.name.clone()));
        m.insert("phone".into(), phone.map_or(Value::Null, Value::from));
        m
    }

    /// Whether the person is in the owner's address book: the contact has its name (research R12).
    pub fn in_book(&self) -> bool {
        !self.book_name.is_empty()
    }

    /// What the contact matched `--grep` by: `name`, `client_name`, `phone` (FR-022), the first of them.
    pub fn grep(&self, g: &Grep) -> Option<&'static str> {
        if g.name(&self.book_name) {
            Some("name")
        } else if g.name(&self.client_name) {
            Some("client_name")
        } else if g.phone(&self.phone) {
            Some("phone")
        } else {
            None
        }
    }

    /// Whether a name of the contact (either of them) matches.
    pub fn named(&self, g: &Grep) -> bool {
        g.name(&self.book_name) || g.name(&self.client_name)
    }
}

/// The TEXT of `--grep`: a part of a name (folded) or a phone in any form (research R2).
pub struct Grep {
    text: String,
    phone: Option<PhoneQuery>,
}

impl Grep {
    pub fn new(query: &str) -> Grep {
        Grep { text: fold(query), phone: PhoneQuery::parse(query) }
    }

    pub fn name(&self, name: &str) -> bool {
        !self.text.is_empty() && fold(name).contains(&self.text)
    }

    pub fn phone(&self, number: &str) -> bool {
        self.phone.as_ref().is_some_and(|p| p.matches(number))
    }
}

/// What `contacts` adds to a contact (spec 006): the birthday (`YYYY-MM-DD`, or empty) and the id of its
/// avatar.
#[derive(Clone, Debug, Default)]
pub struct Extras {
    pub birthday: String,
    pub avatar: String,
}

impl Data {
    /// The birthday and the avatar of every contact that has one (spec 006 FR-002, FR-007); a birthday that is
    /// not `YYYY-MM-DD` is left out.
    pub fn contact_extras(&self) -> Result<std::collections::HashMap<i64, Extras>> {
        let mut st = self.con.prepare(&crate::viber::sql::contact_extras(&self.con)?)?;
        let mut rows = st.query([])?;
        let mut out = std::collections::HashMap::new();
        while let Some(r) = rows.next()? {
            let Some(id) = crate::base::sqlite::json(r.get_ref(0)?).as_i64() else { continue };
            let birthday = crate::base::sqlite::text(r.get_ref(1)?);
            let ok = birthday.len() == 10
                && birthday.char_indices().all(|(i, c)| if i == 4 || i == 7 { c == '-' } else { c.is_ascii_digit() });
            let avatar = crate::base::sqlite::text(r.get_ref(2)?);
            out.insert(id, Extras { birthday: if ok { birthday } else { String::new() }, avatar });
        }
        Ok(out)
    }

    /// The author of `--from` (FR-006): `me`; an id; an exact name; a phone (every contact with it); a
    /// unique part of a name. The owner's own contact is `me`.
    pub fn resolve_author(&self, spec: &str) -> Result<Author> {
        let low = fold(spec.trim());
        if low == "me" {
            return Ok(Author::Me);
        }
        if low.is_empty() {
            return fail("--from needs a contact: an id, a name, a phone or me");
        }
        let known: Vec<&Contact> =
            self.contacts.iter().filter(|c| !(c.name.is_empty() && c.phone.is_empty())).collect();
        let pick = |ids: Vec<i64>| {
            if ids.contains(&self.self_id) { Author::Me } else { Author::Contacts(ids) }
        };
        if !spec.is_empty()
            && spec.chars().all(|c| c.is_ascii_digit())
            && spec.len() < 9
            && let Some(c) = spec.parse::<i64>().ok().and_then(|id| self.contact(id))
        {
            return Ok(pick(vec![c.id]));
        }
        let names = |c: &Contact| [&c.book_name, &c.client_name].map(|n| fold(n));
        let exact: Vec<&Contact> = known.iter().copied().filter(|c| names(c).contains(&low)).collect();
        if exact.len() == 1 {
            return Ok(pick(vec![exact[0].id]));
        }
        if let Some(phone) = PhoneQuery::parse(spec).filter(PhoneQuery::is_whole) {
            let ids: Vec<i64> = known.iter().filter(|c| phone.matches(&c.phone)).map(|c| c.id).collect();
            if !ids.is_empty() {
                return Ok(pick(ids));
            }
        }
        let part: Vec<&Contact> = known.iter().copied().filter(|c| names(c).iter().any(|n| n.contains(&low))).collect();
        match (exact.len(), part.len()) {
            (0, 1) => Ok(pick(vec![part[0].id])),
            (0, 0) => fail(format!("no contact matches '{spec}'; see `viberdb contacts`")),
            _ => {
                let many = if exact.is_empty() { &part } else { &exact };
                let listing: Vec<String> = many.iter().take(20).map(|c| format!("  {}\t{}", c.id, c.name)).collect();
                fail(format!("{} contacts match '{spec}', use the id:\n{}", many.len(), listing.join("\n")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contact(book: &str, client: &str, phone: &str) -> Contact {
        let name = if book.is_empty() { client } else { book };
        Contact { id: 7, name: name.into(), phone: phone.into(), book_name: book.into(), client_name: client.into() }
    }

    #[test]
    fn grep_says_what_matched() {
        let c = contact("\u{2068}Пётр\u{2069}", "Petya", "+375291234567");
        assert_eq!(c.grep(&Grep::new("петр")), Some("name"));
        assert_eq!(c.grep(&Grep::new("PETYA")), Some("client_name"));
        assert_eq!(c.grep(&Grep::new("8 029 123-45-67")), Some("phone"));
        assert_eq!(c.grep(&Grep::new("12")), Some("phone"));
        assert_eq!(c.grep(&Grep::new("ivan")), None);
        assert_eq!(contact("", "Bobby", "").grep(&Grep::new("bob")), Some("client_name"));
    }
}
