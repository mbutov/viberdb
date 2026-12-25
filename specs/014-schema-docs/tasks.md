# Tasks: Viber database schema documentation for `sql` queries

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md); FR-006 and FR-007 of
[016](../016-old-viber-versions/spec.md)

**Tests**: required (constitution VI): the samples on the synthetic histories of schemas 69, 83, 85,
the codes against the documentation, the golden outputs; no real history.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can be done in parallel (other files, no open dependencies)
- **[Story]**: the user story of spec.md (US1-US3), or 016 for its FR-006, FR-007

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `AGENTS.md`,
`docs/{en,ru}/changes.md` under 0.7.0) and golden outputs; before it `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, data-model.md, contracts/cli.md, tasks.md; the decisions of the agent
  in the Clarifications of the spec

## Phase 2: Code 66 (Edge Cases, 008 FR-009)

**Goal**: viberdb no longer reads the group service messages 66, 67, 69 as deleted messages.

**Independent Test**: golden outputs: message 7 of the synthetic history (code 66) is `service` and is
not in `--deleted`; the unit test of `TypeSet`.

- [x] T002 [US2] `src/viber/codes.rs`: 66, 67, 69 -> `service`; `DELETED` only 72, no
  `DELETED_BY_ADMIN`; `src/viber/sql.rs` `deleted_condition`; unit tests
- [x] T003 [US2] golden outputs (`VIBERDB_BLESS=1`), the diff explained in the PR
- [x] T004 [US2] `docs/{en,ru}/schema.md`: 66 is "member added", `Body` of a voice message is an upload
  id; `llms.txt`, `AGENTS.md`, `changes.md`

## Phase 3: User Story 1 and User Story 2 - The tables and the codes (P1, P2)

**Goal**: an agent finds every table, column and code it needs for a query, with the source of each
code, from `viberdb docs schema`.

**Independent Test**: `docs schema` prints the pages; the test of the codes; the test of the pages and
headings in both languages.

- [x] T005 [P] [US1] `docs/{en,ru}/schema.md`: what `sql` reads (cache, `--backup`, `--plain`, any
  SQLite program on a backup), the files of a profile and `config.db`, how to tell the schema, times
  and ids, the tables and columns of 69 and of 83, 85 with their meaning, units and links, the viberdb
  tables of a backup copy (kept)
- [x] T006 [P] [US2] `docs/{en,ru}/codes.md`: `Events.Type`, message types (with the word of `type`),
  statuses, direction, message and client flags, `ChatInfo.Flags`, `PGType`, `PGRole`, call type and
  outcome, reaction kinds, `Info` keys, metadata types; each with versions and source
- [x] T007 [US2] `src/viber/codes.rs`: the test that every code viberdb names or uses is in
  `docs/{en,ru}/codes.md` (FR-006)
- [x] T008 [US1] `build.rs`, `src/setup/bundle.rs`: the new pages in `llms-full.txt`, `SCHEMA` (the
  pages of the schema); `src/cmd/docs.rs`: TOPIC `schema`; unit tests; golden `help/docs.text`
- [x] T009 [US1] `src/viber/schema.rs`, `src/cmd/info.rs`: the described schemas, a string schema
  (`13.9.0.2`) as a string; unit tests
- [x] T010 [US1] `zensical.{en,ru}.toml`: the navigation; `index.md` and `llms.txt`: `docs schema`;
  `AGENTS.md`; `changes.md`

## Phase 4: User Story 3, 016 FR-006 and FR-007 - Versions, old schemas, transitions (P3)

In the PR of Phase 3: the pages link each other.

**Goal**: the list of supported Viber versions and schemas, every old schema and every transition from
`13.9.0.2` to 85, in our own words.

**Independent Test**: the page names every described schema and each transition between neighbours
(SC-003 of 016); the headings match in both languages.

- [x] T011 [016] `docs/{en,ru}/versions.md`: the table of versions (platform, schema, format, read by
  viberdb or only described), how the format depends on the profile
- [x] T012 [016] [US3] the old schemas `13.9.0.2`, 18, 40, 48, 51, 59, 60, 67: how each differs from 69
- [x] T013 [016] [US3] the transitions `13.9.0.2` -> 18 (the string steps summed up), 18 -> 40,
  40 -> 48, 48 -> 51, 51 -> 59, 59 -> 60, 60 -> 67, 67 -> 69, 69 -> 83 (with the mapping of columns),
  83 -> 85: tables, columns, indexes, data moves, what Viber drops
- [x] T014 [016] `src/viber/schema.rs`: a test that every schema `schema::described` knows is a
  row of the table of versions in `versions.md`; `changes.md`

## Phase 5: User Story 1 - The samples (P1)

**Goal**: 10 typical samples that run on every supported schema.

**Independent Test**: `tests/samples.rs` runs each sample on 69, 83 and 85 and compares the output.

- [x] T015 [US1] `tests/support/history.rs`: `samples_sql` - calls, likes, roles, quotes in the real
  tables of each schema (R4)
- [x] T016 [US1] `tests/samples.rs`: the samples read from `docs/en/queries.md`, one block per schema,
  the same SQL in `docs/ru/queries.md`, the outputs against `tests/golden/samples/`
- [x] T017 [US1] `docs/{en,ru}/queries.md`: the 10 samples of FR-004 (a chat for a period, who wrote
  how much, replies, edits and deleted messages, reactions, files, calls, members, text search,
  message with contact, chat and local time); the golden outputs; `changes.md`

## Phase 6: Live checks (the owner)

- [x] T018 `viberdb info --format json` on Linux 27.3 (69), Linux 29.7 (83), macOS 29.9.2, Windows
  29.9.2 (85): `schema_version`, `schema_described` true, `viber_version`; write down the schema
  number of macOS 29.9.2 in `versions.md`
  Done 2026-12-25 (master build): work computer Linux 27.3 schema 69, the Linux 29.7 stage of the Ubuntu
  VM 83, Mac mini 29.9.2 (a profile updated from 18.6) 85, Windows VM 29.11 86; `schema_described` true
  on each. A new macOS 29.9.2 profile showed the tables of 83 before (2026-12-21); the updated one is 85:
  versions.md says so.
- [x] T019 the 10 samples through `viberdb sql` on each of these profiles: no error, the answer
  plausible against `messages` and Viber
  Done 2026-12-25 on the same four profiles: the 10 samples (the block of each schema) ran with exit 0
  and no error on each. On the work computer samples 2, 4, 6-10 give rows; on the small test profiles the
  samples that name the chat ids, tokens and words of the example data of the page (1, 3, 5, 6, 8, 9)
  give none, and there are no calls (7).
- [x] T020 `search --type service` on the laptop (29.7): the group service messages 66, 69, 77 are
  there; `search --deleted` has only code 72 (and marked messages of a backup copy)
  Done 2026-12-25 on the laptop (29.7, schema 83): `search --type service` gives 82 messages, by code 66: 34,
  67: 1, 69: 18, 77: 29 (every row of 66, 69, 77 of Events); `search --deleted` gives 59, all of code 72.
- [x] T021 `viberdb info --plain` on the copies of the Windows research profile (`13.9.0.2`, 40, 67,
  69): `schema_version` is `"13.9.0.2"`, 40, 67, 69, `schema_described` true
  Done 2026-12-25 on the kept profiles of the study in the VM (spec 016 T014): `info` gives
  `schema_version` `"13.9.0.2"`, 18, 40, 48, 51, 59, 60, 67, 69 and `schema_described` true.
- [x] T022 SC-004: no real name, phone, text or token of the owner's profiles in `docs/{en,ru}` (a
  list made on the owner's machine, not published)
  Done 2026-12-25: 2664 terms of the work profile (parts of contact names of 5+ letters, the last 9
  digits of every phone, chat names of 6+ letters; in a private file, deleted after) against every file
  of the repository (945): no phone; the word matches are common words or parts of words ("удалена",
  "медиана", "Service", "Voice") and the name of the author; two example words of the docs and the
  specs that also stand in names of real chats and contacts were replaced by neutral ones.
- [ ] T023 SC-001: an agent with only `viberdb docs` and `viberdb sql` solves at least 8 of 10 control
  tasks on each schema
- [ ] T024 a new (encrypted) profile of Windows 26.8.4 or 27.3: whether viberdb reads it with the
  `machine-id` key; then `versions.md` says "read" for it

## Dependencies

- Phase 2 before Phase 3 (the codes test sees the corrected codes); Phase 3 before 4 and 5 (the pages
  and `docs schema`); 4 and 5 are independent.
