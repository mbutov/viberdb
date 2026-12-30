//! The messages around the matches of a search (spec 005 FR-010, FR-013, research R9): per chat the keys of
//! its messages in time order, the ranges around the matches joined when they overlap or touch, each range
//! a block.

use super::Data;
use super::message::Query;
use super::record::Message;
use crate::base::error::Result;

/// A message as `messages` orders it: time, then event id.
pub type Key = (i64, i64);

/// A block of context: a chat, its first and last message, the place of its first match in the output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub chat: i64,
    pub first: Key,
    pub last: Key,
    /// a match Viber stored without a chat: it alone, nothing is around it
    pub alone: bool,
    rank: usize,
}

/// The ranges `[p - before, p + after]` of the sorted positions in a list of `n`, joined when they overlap
/// or touch.
pub fn ranges(positions: &[usize], n: usize, before: usize, after: usize) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &p in positions {
        let (from, to) = (p.saturating_sub(before), p.saturating_add(after).min(n.saturating_sub(1)));
        match out.last_mut() {
            Some(last) if from <= last.1 + 1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

impl Data {
    /// The blocks around the matches, given as (chat, key) in the order of output; blocks come in the order
    /// of their first match.
    pub fn blocks(&self, hits: &[(i64, Key)], before: usize, after: usize) -> Result<Vec<Block>> {
        let mut chats: Vec<i64> = hits.iter().map(|h| h.0).collect();
        chats.sort_unstable();
        chats.dedup();
        let mut out = Vec::new();
        for chat in chats {
            let keys = self.keys(&Query { chat_ids: Some(&[chat]), ..Default::default() })?;
            let mut mine: Vec<(usize, usize)> = hits
                .iter()
                .enumerate()
                .filter(|(_, h)| h.0 == chat)
                .filter_map(|(rank, h)| keys.binary_search(&h.1).ok().map(|p| (p, rank)))
                .collect();
            mine.sort_unstable();
            let positions: Vec<usize> = mine.iter().map(|m| m.0).collect();
            for (from, to) in ranges(&positions, keys.len(), before, after) {
                let rank = mine.iter().filter(|m| (from..=to).contains(&m.0)).map(|m| m.1).min().unwrap_or(0);
                out.push(Block { chat, first: keys[from], last: keys[to], alone: false, rank });
            }
            for (rank, h) in hits.iter().enumerate().filter(|(_, h)| h.0 == chat) {
                if keys.binary_search(&h.1).is_err() {
                    out.push(Block { chat, first: h.1, last: h.1, alone: true, rank });
                }
            }
        }
        out.sort_by_key(|b| b.rank);
        Ok(out)
    }

    /// The messages of a block in time order.
    pub fn block(&self, b: &Block, mut each: impl FnMut(Message) -> Result<()>) -> Result<()> {
        let q = Query {
            chat_ids: Some(&[b.chat]),
            since: Some(b.first.0),
            until: Some(b.last.0 + 1),
            ..Default::default()
        };
        self.messages(&q, |m| {
            let key = (m.ts_ms(), m.event_id);
            if (b.first..=b.last).contains(&key) { each(m) } else { Ok(()) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_join_when_they_overlap_or_touch() {
        // 20 messages, matches in the 5th and the 7th (positions 4, 6), 2 around: messages 3-9 once
        assert_eq!(ranges(&[4, 6], 20, 2, 2), [(2, 8)]);
        assert_eq!(ranges(&[4, 9], 20, 2, 2), [(2, 11)], "touching: 2-6 and 7-11");
        assert_eq!(ranges(&[4, 10], 20, 2, 2), [(2, 6), (8, 12)]);
        assert_eq!(ranges(&[0, 19], 20, 3, 3), [(0, 3), (16, 19)], "the edges of a chat");
        assert_eq!(ranges(&[5], 20, 0, 0), [(5, 5)]);
        assert_eq!(ranges(&[1], 3, 0, 5), [(1, 2)]);
        assert_eq!(ranges(&[1], 3, usize::MAX, usize::MAX), [(0, 2)]);
    }
}
