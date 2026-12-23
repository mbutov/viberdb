//! Candidate keys of the SEE-encrypted viber.db.
//!
//! Two schemes are known (see docs/en/keys.md):
//! * machine-id - SHA-256 over SHA-1 digests of /etc/machine-id and Accounts.TimeStamp
//!   from config.db; used by current Viber builds (27.x and later);
//! * username - hex of "aes128:" + reversed OS user name; used by older builds.

use sha1::{Digest, Sha1};
use sha2::Sha256;

const SALT: &[u8] = b"0987654321";

/// Lowercase hex, as hash::hex: this file stays self-contained, the tests include it by its path.
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 64 hex chars: SHA-256 of hex(last 15 bytes of sha1 A + first 5 bytes of sha1 B).
pub fn machine_id_key(machine_id: &str, timestamp: &str) -> String {
    let mid = machine_id.trim().as_bytes();
    let ts = timestamp.as_bytes();

    // A: the first 30 bytes of the machine id (zero padded), the salt, the timestamp
    let mut a = vec![0u8; 40 + ts.len()];
    let head = mid.len().min(30);
    a[..head].copy_from_slice(&mid[..head]);
    a[30..40].copy_from_slice(SALT);
    a[40..].copy_from_slice(ts);
    let sha_a = Sha1::digest(&a);
    let last15 = &sha_a[sha_a.len() - 15..];

    // B: the salt, the timestamp, the last 30 bytes of the machine id (zero padded)
    let mut b = vec![0u8; 10 + ts.len() + 30];
    b[..10].copy_from_slice(SALT);
    b[10..10 + ts.len()].copy_from_slice(ts);
    let tail = &mid[mid.len().saturating_sub(30)..];
    b[10 + ts.len()..10 + ts.len() + tail.len()].copy_from_slice(tail);
    let sha_b = Sha1::digest(&b);
    let first5 = &sha_b[..5];

    let joined = [last15, first5].concat();
    hex(&Sha256::digest(hex(&joined).as_bytes()))
}

pub fn username_key(user: &str) -> String {
    let reversed: String = user.chars().rev().collect();
    hex(format!("aes128:{reversed}").as_bytes())
}

/// The machine id as Viber for Windows makes it from MachineGuid: without `{`, `}`, `-` and `/`, the case
/// kept. A value given by the user may still have them (copied from the registry); macOS uses its
/// IOPlatformUUID with the dashes, so both are tried.
pub fn without_guid_marks(machine_id: &str) -> String {
    machine_id.trim().chars().filter(|c| !matches!(c, '{' | '}' | '-' | '/')).collect()
}

/// (scheme, hexkey) in the order to try.
pub fn candidates(
    machine_id: &str,
    timestamp: Option<&str>,
    users: &[String],
    explicit: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(k) = explicit.filter(|k| !k.is_empty()) {
        out.push(("explicit", k.to_string()));
    }
    if let Some(ts) = timestamp.filter(|ts| !machine_id.is_empty() && !ts.is_empty() && *ts != "0") {
        out.push(("machine-id", machine_id_key(machine_id, ts)));
        let stripped = without_guid_marks(machine_id);
        if !stripped.is_empty() && stripped != machine_id.trim() {
            out.push(("machine-id", machine_id_key(&stripped, ts)));
        }
    }
    for u in users.iter().filter(|u| !u.is_empty()) {
        let c = ("username", username_key(u));
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn username_key_vector() {
        assert_eq!(username_key("alice"), "6165733132383a6563696c61");
    }

    #[test]
    fn machine_id_key_vector() {
        // regression vector; the formula matches the original research script
        assert_eq!(
            machine_id_key("0123456789abcdef0123456789abcdef", "1700000000"),
            "a8ada8e3c093e42ce6bae39a2bb9ec25ee3a6a1e9f8062971c377be147d84624"
        );
    }

    #[test]
    fn a_machine_guid_with_dashes_also_gives_the_key_without_them() {
        const AS_GIVEN: &str = "69f7cdff19b1b9a634b9dbc385709f72fe198275964ece44562cd7bd685db080";
        const STRIPPED: &str = "a8ada8e3c093e42ce6bae39a2bb9ec25ee3a6a1e9f8062971c377be147d84624";
        let keys = |id: &str| -> Vec<String> {
            candidates(id, Some("1700000000"), &[], None).into_iter().map(|(_, k)| k).collect()
        };
        assert_eq!(keys("01234567-89ab-cdef-0123-456789abcdef"), [AS_GIVEN, STRIPPED]);
        assert_eq!(keys("0123456789abcdef0123456789abcdef"), [STRIPPED]);
        assert_eq!(keys("{01234567-89ab-cdef-0123-456789abcdef}")[1], STRIPPED);
        assert_eq!(without_guid_marks(" {0123ABCD-4567/89EF} "), "0123ABCD456789EF", "the case is kept");
    }

    #[test]
    fn candidates_order() {
        let users = vec!["u".to_string(), "u".to_string()];
        let c = candidates("0123456789abcdef0123456789abcdef", Some("1"), &users, Some("ff"));
        let schemes: Vec<_> = c.iter().map(|(s, _)| *s).collect();
        assert_eq!(schemes, ["explicit", "machine-id", "username"]);
    }
}
