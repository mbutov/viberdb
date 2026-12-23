//! Phone numbers as people type them (spec 005 FR-002, research R2): only the digits count; from 7 digits
//! on the last 9 decide (the country code and the national prefix 8, 80, 0 fall away), fewer digits are a
//! part of the number.

/// The digits of a text.
pub fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

/// Digits that compare as a whole number: from this many on, the tails are compared.
const WHOLE: usize = 7;
/// The digits of the operator code and the subscriber number.
const TAIL: usize = 9;

/// A query typed as a phone: digits, maybe with spaces, `+`, `-`, brackets and dots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhoneQuery {
    digits: String,
}

impl PhoneQuery {
    /// None when the text is not a phone (no digits, or other characters).
    pub fn parse(s: &str) -> Option<PhoneQuery> {
        let phone_like =
            s.chars().any(|c| c.is_ascii_digit()) && s.chars().all(|c| c.is_ascii_digit() || " +-().".contains(c));
        phone_like.then(|| PhoneQuery { digits: digits(s) })
    }

    /// Whether it is a whole number (7 digits or more), compared by the tail.
    pub fn is_whole(&self) -> bool {
        self.digits.len() >= WHOLE
    }

    /// Whether the number (as stored) is this one: the last min(9, both lengths) digits are equal for a
    /// whole number, else the digits are a part of the number. A national prefix (8, 80, 0) at the start of
    /// the query is also tried without it: national numbers of 8 digits (Lithuania) have no 9 to compare.
    pub fn matches(&self, number: &str) -> bool {
        let n = digits(number);
        if n.is_empty() {
            return false;
        }
        if !self.is_whole() {
            return n.contains(&self.digits);
        }
        let q = self.digits.as_str();
        let bare = ["80", "8", "0"].iter().filter_map(|p| q.strip_prefix(p)).filter(|b| b.len() >= WHOLE);
        std::iter::once(q).chain(bare).any(|q| tails_equal(q, &n))
    }
}

/// The last min(9, both lengths) digits are the same.
fn tails_equal(a: &str, b: &str) -> bool {
    let k = TAIL.min(a.len()).min(b.len());
    a[a.len() - k..] == b[b.len() - k..]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(query: &str, number: &str) -> bool {
        PhoneQuery::parse(query).is_some_and(|q| q.matches(number))
    }

    /// SC-001: six forms of a number of each of six countries.
    #[test]
    fn six_forms_of_six_countries() {
        let cases: [(&str, [&str; 6]); 6] = [
            (
                "+375291234567",
                [
                    "+375291234567",
                    "+375 29 123 45 67",
                    "+375-29-123-45-67",
                    "(029) 123 45 67",
                    "80291234567",
                    "291234567",
                ],
            ),
            (
                "+79123456789",
                [
                    "+79123456789",
                    "+7 912 345 67 89",
                    "+7-912-345-67-89",
                    "8 (912) 345-67-89",
                    "89123456789",
                    "9123456789",
                ],
            ),
            (
                "+380671234567",
                [
                    "+380671234567",
                    "+380 67 123 4567",
                    "+380-67-123-45-67",
                    "(067) 123 45 67",
                    "0671234567",
                    "671234567",
                ],
            ),
            (
                "+48512345678",
                ["+48512345678", "+48 512 345 678", "+48-512-345-678", "(512) 345 678", "0512345678", "512345678"],
            ),
            (
                "+37061234567",
                ["+37061234567", "+370 612 34567", "+370-612-34567", "(612) 345 67", "8 612 34567", "61234567"],
            ),
            (
                "+12125550123",
                [
                    "+12125550123",
                    "+1 212 555 0123",
                    "+1-212-555-0123",
                    "(212) 555-0123",
                    "1 212.555.0123",
                    "2125550123",
                ],
            ),
        ];
        for (number, forms) in cases {
            for f in forms {
                assert!(hit(f, number), "{f} should find {number}");
            }
        }
    }

    #[test]
    fn other_numbers_and_short_queries() {
        assert!(!hit("+375 29 765-43-21", "+375291234567"));
        assert!(!hit("+375 33 123-45-67", "+375291234567"), "another operator code");
        assert!(hit("123-45-67", "+375291234567"), "a local number of 7 digits");
        assert!(hit("12", "+375291234567") && hit("4567", "+375291234567"));
        assert!(!hit("98", "+375291234567"));
        assert!(PhoneQuery::parse("Alice 12").is_none() && PhoneQuery::parse("+ -").is_none());
        assert!(!hit("291234567", ""));
    }
}
