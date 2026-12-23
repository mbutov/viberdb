# Research: Search in chats and contacts

Decisions of the agent of 2026-12-23 are marked (A) and recorded in the Clarifications of the spec as
"agent decision 2026-12-23, for the owner to review".

## R1. Folding for comparison (FR-001)

- Decision: one function `fold`: Unicode lowercase (`to_lowercase`), "ё" -> "е", without the
  isolation marks U+2066-U+2069 and U+200E/U+200F. It compares the names of chats and contacts
  (`--grep`, CHAT, `--from`) and the text of a substring, word, form and fuzzy search; the query is
  folded the same way.
- For `--regex` the text and the expression are folded only by "ё" -> "е" ("Ё" -> "Е"); the engine
  ignores case itself (`case_insensitive`), so classes such as `\p{Lu}` keep working.
- Why: SQLite `LIKE` and `lower` fold ASCII only; `vdb_contains` already folds case, "ё" and the
  marks are added.

## R2. Phone numbers (FR-002, Assumptions)

- Only the digits of the query and of the number count. A query is a phone when it has digits and
  its other characters are space, `+`, `-`, `(`, `)`, `.`.
- 7 digits or more in the query: the last `k = min(9, digits of the query, digits of the number)`
  digits are compared (A): for 9 digits and more that is the last 9 (operator code and subscriber
  number; the country code and the national prefix `8`, `80`, `0` fall away), for 7-8 digits a local
  number without the operator code.
- A national prefix (`8`, `80`, `0`) at the start of a query is also tried without it (A): national
  numbers of 8 digits (Lithuania, `8 612 34567` for `+370 612 34567`) have no 9 digits to compare, and
  with the prefix the 9th digit from the end would be the prefix against the country code.
- Fewer than 7 digits: the digits of the query are looked for as a part of the digits of the number,
  and the query as plain text in the name.
- SC-001 check: numbers of Belarus (`+375 29 123-45-67`, `80291234567`, `(029) 123 45 67`), Russia
  (`+7 912 345-67-89`, `8 912 345 67 89`), Ukraine (`+380 67 123 4567`, `067 123 45 67`), Poland
  (`+48 512 345 678`, `512-345-678`), Lithuania (`+370 612 34567`, `8 612 34567`), the USA
  (`+1 (212) 555-0123`, `212.555.0123`) - a unit test in `history/phone.rs`.
- One number with two contacts: both are listed (each is compared).

## R3. The matcher and the `match` field (FR-009, FR-011, FR-022)

- Decision: a `Matcher` (substring, words, regex, forms, fuzzy) checks the fields of a message in the
  order of FR-022 and gives the first that matched: `text` (`Body`), `file_name`
  (`fileInfo.FileName`), `link` (`Text`, `Title`, `URL` of a preview), `contact` (`Name`,
  `PhoneNumber` of a shared contact), `pin` (`pin.text`), `invite` (`groupReferralInfo.groupName`,
  `inviteCommunityInfo.communityName`, `communityDescription`, `chatReferralInfo.name`), `meta` (with
  `--meta`: the whole JSON of `Info` as text, keys and technical values too).
- The SQL function `vdb_match(Body, Info)` is registered on the connection before a query with the
  matcher of that query and returns the number of the field (0: no match): `vdb_match(...) > 0`
  drops rows before a record is built, the number becomes `match`.
- The quote of a reply (`quote`) is not searched, as before.
- The number of all matches (FR-014): rows after the limit are only counted, no record is built.

## R4. Regular expressions (FR-009, SC-003): the dependency `regex`

- Decision: the crate `regex` (1.x, MIT/Apache-2.0, the Rust project): finite automata, time linear
  in the length of the text for any expression, no backreferences or lookaround - exactly the syntax
  of the Assumptions. Case-insensitive (Unicode). A parse error is the text of the library with the
  expression and a mark of the place (`^`), exit code 1.
- An expression that matches the empty text (`is_match("")`) exits with code 1: it would find
  everything.
- `--regex` with `--word`: `\b(?:...)\b`, Unicode word boundaries.
- Alternatives: an own engine (a project of its own, risk of exponential backtracking),
  `fancy-regex` (backtracking, breaks SC-003). FR-009 cannot be met without a dependency
  (constitution X).

## R5. Word forms (FR-015): the dependency `rust-stemmers`

- Decision: the crate `rust-stemmers` 1.2 (MIT/BSD-3, Snowball; tantivy stems with it): the Snowball
  algorithms for Russian and English. It brings `serde_derive` (the other procedural macro crates are
  already there through `clap`).
- Words: runs of letters, digits and `_` (FR-008). A Cyrillic word goes to the Russian stemmer, a
  Latin one to the English stemmer, a number and anything else is compared as a whole word (A: User
  Story 6, scenario 2 says "a Latin word is searched as a whole word", FR-015 says "forms of Russian
  and English words"; FR-015 is taken, a word without an English ending is a whole word anyway).
  Folding R1 comes before stemming.
- Several words in the query: consecutive words of the text with the same stems (A).
- A quick cut: a Snowball stem is the beginning of the folded word, so a text without the stem as a
  substring is not split into words.
- Alternatives: an own stemmer (Russian Snowball and Porter2, about 500 lines of rules of no use for
  the project otherwise), `waken_snowball` (no dependencies, but version 0.1.0 of an unknown
  publisher), `snowball_stemmers_rs` (the same `serde`). Own comparison of endings without a
  dictionary would repeat the Snowball rules, worse.

## R6. Fuzzy search (FR-018)

- The Levenshtein distance by characters between a word of the query and a word of the text (after
  folding R1): the threshold by the length of the query word - no edits up to 3 letters, 1 edit for
  4-7, 2 for longer than 7.
- Several words: consecutive words of the text, each within its threshold (A).
- A cut: words whose lengths differ by more than the threshold are not compared.
- Own code (30 lines), no dependency.

## R7. Whole words (FR-008)

- The query (folded) matches where the character before it and after it (if any) is not a letter, a
  digit or `_`; an edge of the query that is not a letter or digit itself needs no boundary.
- Own code, without `regex`.

## R8. Filters (FR-005 - FR-007, FR-023)

- `--from`: a contact as CHAT (FR-006): `me`; an id (digits only, shorter than 9); an exact name
  (folding R1); a phone (R2, 7 digits or more); a unique part of a name. Ambiguous: exit code 1 and up
  to 20 candidates (`id`, name); none: exit code 1. The owner's contact is the same as `me`. Own
  messages are `Direction = 1`, others are incoming with the `ContactID` of the contact (A).
- `--type`: the names of the field `type` (`text`, `photo`, ... `call`, `typeN`, `unknown`), comma
  separated or repeated; an unknown name or `reaction` exits with code 1 and the list (search has no
  reactions). Names -> codes in `viber/codes.rs`, the condition in `viber/sql.rs`.
- `--kind group|direct`: the chats of that kind from the list of `chats`; with `--chat` - both.
- `--deleted`: type `deleted` (codes 66, 72) or the mark of a backup copy (`ViberdbDeleted`); in
  `messages`, `search`, `attachments` (the commands of 003, 007, 009, 010 get it with their specs).
- No text and no filter: exit code 1, `search needs TEXT or a filter (...)`. `--limit` and the order
  are not filters.

## R9. Context (FR-010, FR-013)

- For each chat with matches the keys `(TimeStamp, EventID)` of all its messages are read in the order
  of `messages` (no reactions, no shown edits); the positions of the matches by binary search; the
  ranges `[p - before, p + after]` are joined when they overlap or touch (A); each range is a block;
  the messages of a block are read with one query by chat and time.
- Blocks are numbered from 1 in the order of output; blocks follow the order of their matches (newest
  first, `--oldest` oldest first), messages inside a block by time.
- `hit`: true only for the matches that are printed (within `--limit`); a match beyond the limit that
  falls into a context is a context record (`hit` false, `match` null) (A).
- Without context: `hit` true, `block` null (A).
- Text: a line `--` before each block but the first; a match starts with `* `, a context line with
  two spaces (A).

## R10. Summary and order (FR-012 - FR-014)

- `--summary` (with `--by chat`, the default `chat`): per chat `chat_id`, `chat`, `kind`, `messages`,
  `first`, `last`; every match counts, `--limit` limits the rows of the summary (as `--top` by the
  common convention) (A); the order is by `messages` descending, then by `last` (A). The only dimension
  is `chat` (FR-012).
- `--oldest`: oldest first. More matches than `--limit`: `viberdb: N matches, M shown (--limit)` on
  stderr.

## R11. Forwarded messages (FR-020)

- The normalized subquery of messages gets two columns: the message flag (`Messages.Flag` in 27.x,
  `Events.MessageFlag` in 29.x; 0 without the column) and the client flag (`Events.ClientFlag`, 0
  without the column). `forwarded` = `Info` has the key `generalFwdInfo`, or bit 23 (0x800000) of the
  flag is set, or, for an outgoing message, bit 4 of the client flag (A: the one observation of 29.9.2
  was an outgoing message; the meaning of the bit for incoming ones is not checked). Type `deleted`:
  null.
- Its place in the record: after `edited` (A).

## R12. Phones of people outside the address book (FR-019)

- "In the address book": the contact has a non-empty `Contact.Name` (the name of the address book;
  `ClientName` is the name the person gave in Viber) (A; to be checked on live profiles).
- Without the global `--phones` the phone of such a person is null in `sender_phone` and `phone`
  (`contacts`) and is left out of `phones` (`chats`); the owner's phone is always shown. Such a person
  without a Viber name is `contact N` as a sender and as the name of a direct chat (the phone used to
  stand in for it; `contacts` keeps its empty `name`) (A).
- `--grep` and `--from` find them by the phone without `--phones` too, `match` = `phone`.
- `sql` prints the database as it is (A): it is direct access to the tables, not a record of the
  history. The text of a shared contact (type `contact`) is the content of a message, not the phone
  of a member (A).
