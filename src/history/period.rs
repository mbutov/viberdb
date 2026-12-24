//! The period a source of the history covers (spec 002 FR-024, FR-033; 003 FR-021): a message older than
//! the oldest message of the source was not deleted in Viber, the source just does not reach so far back.
//! A community keeps only its recent history, so its own oldest message counts too. Time 0 does not count.

use std::collections::HashMap;

#[derive(Debug, Default)]
pub struct Period {
    start: Option<i64>,
    chats: HashMap<i64, i64>,
}

impl Period {
    /// A message of the source at `ts` (epoch ms).
    pub fn see(&mut self, ts: i64) {
        if ts > 0 {
            self.start = Some(self.start.map_or(ts, |s| s.min(ts)));
        }
    }

    /// A message of the source in a chat whose own period counts (a community).
    pub fn see_in(&mut self, chat: i64, ts: i64) {
        if ts > 0 {
            let first = self.chats.entry(chat).or_insert(ts);
            *first = (*first).min(ts);
        }
    }

    /// Whether a message of `chat` at `ts` is inside the period: then its absence from the source means it
    /// was deleted.
    pub fn contains(&self, chat: i64, ts: i64) -> bool {
        self.start.is_some_and(|s| ts >= s) && self.chats.get(&chat).is_none_or(|&first| ts >= first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_oldest_message_starts_the_period() {
        let mut p = Period::default();
        assert!(!p.contains(1, 100), "an empty source covers nothing");
        for ts in [0, 300, 200] {
            p.see(ts);
        }
        assert!(!p.contains(1, 199));
        assert!(p.contains(1, 200) && p.contains(1, 5000));
    }

    #[test]
    fn a_community_has_its_own_start() {
        let mut p = Period::default();
        p.see(100);
        p.see_in(7, 500);
        p.see_in(7, 0);
        assert!(p.contains(1, 300), "other chats keep the period of the source");
        assert!(!p.contains(7, 300));
        assert!(p.contains(7, 500));
    }
}
