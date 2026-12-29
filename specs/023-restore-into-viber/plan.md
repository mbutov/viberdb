# Implementation Plan: A history of a copy back into Viber

**Spec**: [spec.md](./spec.md)

## Decisions

- **In memory.** The page copy of the cache (`store::cache::in_memory`) becomes `main`, the history of the copy, read by `serialize`, the attached `old`. Neither the profile nor the copy is opened for writing, a dry run is the same run without the last step, and the file gets its name when it is whole (`cache::write_out`).
- **The matching of the merge, not the merge.** Contacts and chats are matched by `sides.rs`, rows copied by `carry.rs` (specs 002 and 004). The rest of the merge does not fit: it fills contacts of the profile, replaces messages and gives negative ids. `Ids::above` gives ids after Viber's counters, in the order of time.
- **Order.** `SortOrder` and `Seq` are kept as they are (see the research of the spec).
- **Edits.** An edit event goes with its message. One of a message the profile has stays out: the row of the profile is not changed, and its text would not match.
- **Chats without messages** (cleared ones, of which every message was deleted) are not added.
- **Split chats.** Proof is a contact of the copy with the keys of two contacts, or a chat of the copy whose messages are in two chats. Two different numbers or ids are never joined. The contact with the number stays, as in the merge by hand.
- **Checks** (`guard.rs`): the digest of the rows of every table of the profile before and after adding, no token twice, integrity, foreign keys, no message without a chat; then the triggers are put back.

## Structure

- `cmd/restore.rs` - options, the output file, the report, the steps
- `backup/history/restore/{mod,guard,pairs,tests}.rs`
- `viber/restore.rs` - the SQL

## Results on a real history (counts only)

The profile as it was before the merge by hand of 2026-12-29 and the copy of now: 42 605 messages, 104 chats and 949 contacts added in 2 seconds; the file has 172 499 messages, which are the 174 682 of the copy without 2 178 posts of communities the profile has and 5 messages the owner deleted. A second run adds nothing. The ten pairs of split chats joined by hand are the ones found, with the same chats that stay (SC-004).
