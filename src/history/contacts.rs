//! Contacts: names, phones, `--grep` (spec 005 FR-001 - FR-003), a contact by id, name or phone.

use serde_json::{Map, Value};

use super::fold::fold;
use super::phone::PhoneQuery;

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
    /// The record of `contacts`.
    pub fn json(&self) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert("id".into(), Value::from(self.id));
        m.insert("name".into(), Value::from(self.name.clone()));
        m.insert("phone".into(), Value::from(self.phone.clone()));
        m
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
