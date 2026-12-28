//! One-time links and the proof of a running server (spec 022 research R5): the browser is opened with a code
//! that gives one session and expires, not with the secret (the command lines of xdg-open and of the browser are
//! seen by other users of the computer); a running server is recognised by a keyed hash of a nonce, so the secret
//! never goes to whatever listens on the port.

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

use crate::base::error::Result;

/// How long a one-time code may wait for the browser.
const CODE_TIME: Duration = Duration::from_secs(600);
/// How many codes wait at most (the oldest goes first).
const MAX_CODES: usize = 16;
/// How old a nonce asking for a code may be: an older one, or one seen before, is refused.
const NONCE_TIME: Duration = Duration::from_secs(10);

/// HMAC-SHA256 of `what` with the key `secret`, in hex (RFC 2104).
pub fn mac(secret: &str, what: &str) -> String {
    const BLOCK: usize = 64;
    let mut key = [0u8; BLOCK];
    if secret.len() > BLOCK {
        key[..32].copy_from_slice(&Sha256::digest(secret.as_bytes()));
    } else {
        key[..secret.len()].copy_from_slice(secret.as_bytes());
    }
    let pad = |x: u8| key.iter().map(|k| k ^ x).collect::<Vec<u8>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(what.as_bytes()).finalize();
    let outer = Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize();
    outer.iter().map(|b| format!("{b:02x}")).collect()
}

/// A new nonce: the time in ms and random bytes.
pub fn nonce() -> Result<String> {
    Ok(format!("{}-{}", now_ms(), &super::guard::new_secret()?[..32]))
}

fn now_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

/// The codes waiting for the browser and the nonces seen lately.
#[derive(Default)]
pub struct Codes {
    codes: Mutex<Vec<(String, Instant)>>,
    seen: Mutex<Vec<(String, Instant)>>,
}

impl Codes {
    /// A new code.
    pub fn make(&self) -> Result<String> {
        let code = super::guard::new_secret()?;
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        codes.retain(|(_, t)| t.elapsed() < CODE_TIME);
        if codes.len() >= MAX_CODES {
            codes.remove(0);
        }
        codes.push((code.clone(), Instant::now()));
        Ok(code)
    }

    /// Whether `code` is one waiting (it is used up).
    pub fn take(&self, code: &str) -> bool {
        let mut codes = self.codes.lock().unwrap_or_else(PoisonError::into_inner);
        codes.retain(|(_, t)| t.elapsed() < CODE_TIME);
        let found = codes.iter().position(|(c, _)| super::guard::same(c, code));
        found.map(|i| codes.remove(i)).is_some()
    }

    /// Whether `nonce` is new and of the last seconds (it is remembered): a request for a code cannot be replayed.
    pub fn fresh(&self, nonce: &str) -> bool {
        let Some(ms) = nonce.split_once('-').and_then(|(t, _)| t.parse::<u128>().ok()) else { return false };
        if now_ms().abs_diff(ms) > NONCE_TIME.as_millis() {
            return false;
        }
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|(_, t)| t.elapsed() < NONCE_TIME * 2);
        if seen.iter().any(|(n, _)| n == nonce) {
            return false;
        }
        seen.push((nonce.to_string(), Instant::now()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_is_hmac_sha256() {
        // RFC 4231, test case 2
        assert_eq!(
            mac("Jefe", "what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn a_code_opens_once() {
        let c = Codes::default();
        let code = c.make().unwrap();
        assert!(!c.take("x") && c.take(&code) && !c.take(&code));
        let all: Vec<String> = (0..MAX_CODES + 1).map(|_| c.make().unwrap()).collect();
        assert!(!c.take(&all[0]) && c.take(&all[MAX_CODES]), "the oldest goes first");
    }

    #[test]
    fn a_nonce_counts_once_and_only_new() {
        let c = Codes::default();
        let n = nonce().unwrap();
        assert!(c.fresh(&n) && !c.fresh(&n));
        let old = format!("{}-ab", now_ms() - 60_000);
        assert!(!c.fresh(&old) && !c.fresh("x") && !c.fresh("12-"));
    }
}
