# Tasks: Search in chats and contacts

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md)

**Tests**: required (constitution VI): unit tests of matching and golden outputs on the synthetic
histories of schemas 69, 83, 85; no real history.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can be done in parallel (other files, no open dependencies)
- **[Story]**: the user story of spec.md (US1-US6)

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `AGENTS.md`,
`docs/{en,ru}/changes.md` under 0.7.0) and golden outputs; before it `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, data-model.md, contracts/cli.md, tasks.md; the spec and its checklist
  in English; the decisions of the agent in Clarifications

## Phase 2: User Story 2 - Find a chat or a contact (P1)

**Goal**: `chats --grep` and `contacts --grep` find by any form of a phone, by "е" for "ё", by the
Viber name and by group members, and say what matched.

**Independent Test**: golden cases on the synthetic history; unit tests of phones (SC-001).

- [x] T002 [P] [US2] `src/history/fold.rs`: `fold` (R1); unit tests: case beyond ASCII, "ё", the
  isolation marks
- [x] T003 [P] [US2] `src/history/phone.rs`: digits, phone-like queries, comparison by the tail (R2);
  unit test with the numbers of SC-001 (6 countries x 6 forms) and short queries
- [x] T004 [US2] `src/history/contacts.rs`: `Contact` with `book_name`, `client_name`, `in_book`;
  `grep` with `match` (`name`, `client_name`, `phone`); `src/cmd/contacts.rs` gives `match`
- [x] T005 [US2] `src/history/chats.rs`: `others` of a chat; `grep` with `match` (`name`, `phone`,
  `member`); CHAT resolved with `fold` and the phones of R2; `src/cmd/chats.rs`
- [x] T006 [US2] `tests/support/history.rs`: a contact with "ё" in the name, a group member found only
  by name; golden cases `chats-grep-*`, `contacts-grep-*` (phone forms, `петр`, member, 2 digits)
- [x] T007 [US2] docs: `--grep` in `docs/{en,ru}/index.md`, `llms.txt`, `AGENTS.md`, `changes.md`

## Phase 3: User Story 1 - Messages by author, type and kind of chat (P1); FR-023

**Goal**: `search` narrows by `--from`, `--type`, `--kind`, `--deleted`, with or without a text; the
records say what matched.

**Independent Test**: golden cases with each filter alone and together on schemas 69, 83, 85 (the same
records, FR-017).

- [x] T008 [US1] `src/viber/codes.rs`, `src/viber/sql.rs`: type names -> codes, the condition on the
  normalized `mtype`; the list of names for the error
- [x] T009 [US1] `src/history/search.rs`: `Matcher::Substring` with folding, the field order of FR-022,
  `vdb_match` registered per query; `Query` with `matcher`, `from`, `types`, `deleted`, an empty chat
  list finding nothing (`src/history/message.rs`); counting past the limit
- [x] T010 [US1] `src/history/contacts.rs`: `resolve_contact` (`me`, id, exact name, phone, unique part;
  ambiguous - the list)
- [x] T011 [US1] `src/cmd/search.rs`: optional TEXT, `--from`, `--type`, `--kind`, `--deleted`; no
  text and no filter - exit code 1; the fields `hit`, `block`, `match`
- [x] T012 [P] [US1] `--deleted` in `src/cmd/messages.rs` and `src/cmd/attachments.rs`
- [x] T013 [US1] golden cases: `search-from`, `search-type`, `search-kind`, `search-filters` (no text),
  `search-deleted`, `messages-deleted`, errors (`errors-search-none`, `errors-type`, `errors-from`);
  `copy-search-deleted` on a backup copy
- [x] T014 [US1] docs and `changes.md`

## Phase 4: User Story 3 and User Story 6 - Whole words, regular expressions, word forms, typos (P2, P3)

**Goal**: `--word`, `--regex`, `--forms`, `--fuzzy`.

**Independent Test**: the table of US3 ("кот", "котик", "который", the contracts) and of US6 (forms of
10 nouns and verbs) as unit tests; golden cases.

- [x] T015 [US3] `Cargo.toml`: `regex` (R4); `Matcher::Words` (R7) and `Matcher::Regex` (ё folding,
  case, `--word` boundaries, the empty-text check, the error with the place)
- [x] T016 [US6] `Cargo.toml`: `rust-stemmers` (R5); `src/history/stem.rs`: words, stems by script,
  Levenshtein (R6); `Matcher::Forms`, `Matcher::Fuzzy`
- [x] T017 [US3] [US6] `src/cmd/search.rs`: the options and their conflicts; unit tests of the tables;
  golden `search-word`, `search-regex`, `search-forms`, `search-fuzzy`, `errors-regex`,
  `errors-regex-empty`
- [x] T018 [US3] [US6] docs: the syntax of the regular expressions, forms, typos; `changes.md`

## Phase 5: User Story 4 and User Story 5 - Context, summary, order (P2, P3)

**Goal**: `--context*`, `--summary --by chat`, `--oldest`, the number of matches on stderr.

**Independent Test**: a chat of 20 messages with matches in the 5th and the 7th: `--context 2` gives
3-9 once; a summary of 3 chats.

- [x] T019 [US4] `src/history/context.rs`: the keys of a chat, ranges joined, blocks (R9); unit tests:
  overlap, touch, the edges of a chat
- [x] T020 [US4] `src/cmd/search.rs`: the context options, `hit` false for context, `block`, the text
  with `--` and `* `
- [x] T021 [US5] `--summary`, `--by chat`, `--oldest` (the note `N matches, M shown (--limit)` came with T011)
- [x] T022 [US4] [US5] golden `search-context`, `search-context-blocks`, `search-context-filter`, `search-summary-limit`,
  `search-context-join`, `search-summary`, `search-oldest`, the limit note in `search-from-me` (the 20
  messages of the independent test are the unit test of `history/context.rs`)
- [x] T023 [US4] [US5] docs and `changes.md`

## Phase 6: FR-020 - forwarded

- [x] T024 `src/viber/schema.rs`, `src/viber/sql.rs`: the flag columns in the normalized subquery
  (0 without the column); `src/viber/codes.rs`: the bits (R11)
- [x] T025 `src/history/message.rs`, `src/history/record.rs`: `forwarded` after `edited`; null for
  `deleted`
- [x] T026 `tests/support/history.rs`: `Messages.Flag` (69), `Events.MessageFlag` (83, 85), a message
  with `generalFwdInfo`, one with bit 23; the client flag 4 in a unit test (`history/mod.rs`); golden outputs
  blessed; docs, `changes.md`

## Phase 7: FR-019 - `--phones`

- [x] T027 `src/cli/source.rs`, `src/cmd/ctx.rs`: the global `--phones`; `Data` knows it
- [x] T028 `src/history/`: the shown phone (`sender_phone`, `contacts.phone`, `chats.phones`), the name
  without the phone as fallback (R12); `--grep`, `--from` still find by phone
- [x] T029 golden outputs with and without `--phones`; docs, `changes.md`

## Phase 8: Checks on the owner's machines (left open for the owner)

- [x] T030 Work computer (27.3, schema 69) and laptop (29.x): `search` with filters and a pattern on
  the largest account, 20 runs each, 95% within 1 s (SC-002); 5 "heavy" regular expressions
  (`(a|aa)*b`, `(\w+\s?)*$`, `.*.*.*=.*`, `[а-я]{2,}\d+`, `(x+x+)+y`) within 3 s (SC-003)
  Done 2026-12-25 on the work computer (schema 69, 131 124 events, 70 MB; the release build, static musl):
  0.8.0 met SC-002 only in 16 of 20 runs (median 0.74 s, `--forms` and `--fuzzy` over 1 s); most of the
  time went into sorting every whole row of the history and into counting the messages of every chat for
  their names. After the two-pass search (this change): 20 of 20 within 1 s, median 0.37 s, at most
  0.62 s; SC-003: the four heavy expressions that are allowed take 0.29-0.38 s, `(\w+\s?)*$` is refused (it
  matches an empty text). The laptop (29.7, schema 83, 130 866 events; i7-7500U, 4 threads) 2026-12-25 with
  the same build: 20 of 20 within 1 s, median 0.42 s, at most 0.80 s (`--fuzzy`); the four heavy expressions
  0.33-0.45 s.
- [ ] T031 "In the address book" = non-empty `Contact.Name` (R12): compare with the address book of
  the phone for 10 contacts and 10 group members without a name
- [x] T032 `forwarded`: the ~900 forwarded messages of the history and a fresh forward in a test chat,
  incoming and outgoing, 27.x and 29.9.2 (R11, especially `ClientFlag` 4)
  Done 2026-12-25 on the work computer (27.x): 1709 of 129 989 messages are forwarded (1639 incoming, 70
  outgoing; photos 903, texts 489, videos 161, links 93, files 53, stickers 6). A file forwarded into the
  test chat from the work computer is an outgoing forward there (27.x) and an incoming forward on the
  Mac mini (29.9.2); the other files of the chat are not.
- [x] T033 `contacts --grep` and `chats --grep` with the phones of 5 real contacts in 6 forms each
  (SC-001)
  Done 2026-12-25 on the work computer: 5 contacts with a +375 phone taken at random, 6 forms each
  (`+375...`, digits only, `+375 xx xxx-xx-xx`, `8 0xx xxx xx xx`, `(0xx) xxxxxxx`, `xxx-xx-xx`): each of
  the 30 found that contact and only it; `chats --grep` finds the direct chat where there is one.
- [ ] T034 `search --forms` and `--fuzzy` on 10 everyday words: share of the found forms and of the
  false matches

## Dependencies & Execution Order

- Phase 1 -> Phase 2 -> Phase 3 -> Phase 4 -> Phase 5; Phase 6 and Phase 7 after Phase 3 (they change
  every message record); Phase 8 after all.
- In Phase 2: T002 and T003 in parallel, then T004, T005.
- In Phase 3: T008, T009, T010 before T011; T012 in parallel with T011.

## Implementation Strategy

1. MVP: Phases 2-3 (finding chats and filtered search).
2. Then patterns (Phase 4), context and summary (Phase 5).
3. The record fields of every command (Phases 6-7) as separate PRs: they change many golden files.
