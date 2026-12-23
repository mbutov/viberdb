# Tasks: Watching over the cache

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md), [quickstart.md](./quickstart.md)

**Tests**: required (constitution, principle VI); only synthetic databases (`tests/support/sample.rs`).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies on unfinished tasks)
- **[Story]**: the user story from spec.md (US1-US4)

## Phase 1: Setup

- [x] T001 Create the modules `src/journal.rs` and `src/deletions.rs`, add them in `src/main.rs`

## Phase 2: Foundational (blocks all stories)

- [x] T002 [P] Deletion journal in `src/journal.rs` (data-model.md, research R3): open without creating, write in one transaction with cutting to the limits 100 000 / 30 days, `gap` mark, read after a position, last position (`sqlite_sequence`), first kept one; tests: limits, positions do not repeat, a missing file is an empty journal
- [x] T003 [P] Candidates and comparison in `src/deletions.rs` (research R1, R2, R6): row numbers from table leaf pages, freed pages by trunk pages, "before" and "after" message rows for both layouts, merge by `EventID`, `me`/`everyone` rules, edits do not count, community cleanup; unit tests on pages and on databases of both layouts
- [x] T004 Cursor of three numbers in `src/data.rs` (`Cursor::parse`, `Display`, research R5); remove `Recent`, `recent()`; parsing tests
- [x] T005 The sync in `src/cache.rs` calls `deletions.rs` and `journal.rs` (research R4): candidates before the write, comparison and journal after it, `SyncReport.deleted`, rebuild - full comparison or `gap`; tests on an encrypted 27.x and 29.x database: deletion for me and for everyone, an old message, a freed page, community cleanup, no journal write without changes, rebuild

**Checkpoint**: any sync writes deletions to the journal.

## Phase 3: User Story 1 - New things in Viber as they are written (P1) - MVP

**Goal**: `watch` over the cache and the journal, without its own copy in memory.

**Independent Test**: `watch` as a process on a synthetic profile: a new message and a deletion are printed within the interval; nothing is written without changes.

- [x] T006 [US1] `src/watch.rs`: events after the cursor from the cache and the journal (research R10), merge of three sequences, `--limit`, warnings about a cursor ahead, a cut journal and a gap; remove `Deletions`
- [x] T007 [US1] `src/decrypt.rs`: `Session` - the key is found once, sync without output to stderr, the lag reason is given to the caller
- [x] T008 [US1] `src/main.rs` `watch`: `--interval` 0.2-60, polling loop (research R8, R9): sync only after a change, lag longer than 30 s - one warning, errors - one message per series, `--refresh` only at the start, removed cache directory - exit code 1, first cache build - a line in stderr; `src/platform.rs`: closed stdout (Unix `poll`)
- [x] T009 [P] [US1] `src/out.rs`: TSV with fixed columns for events (research R13)
- [x] T010 [US1] Tests in `tests/cli.rs`: `watch` as a process - a new message, deletion for me and for everyone; `--plain` - exit code 1; `--interval` out of range - exit code 1; a `--since` cursor of another form - exit code 1

## Phase 4: User Story 2 - Several watchers at once (P2)

**Goal**: one sync per change, each watcher gets each event once.

**Independent Test**: two `watch` and `events` on a synthetic profile, a message - one event for each, the cache is written once.

- [x] T011 [US2] Test in `tests/cli.rs`: two `watch` of one account get the event once each; `synced` of the metadata changes once per change
- [x] T012 [US2] Test in `src/cache.rs`: a second sync of the same change writes nothing (pages, metadata, journal)

## Phase 5: User Story 3 - A burst of messages (P2)

**Goal**: when writes go on without a break, a sync no more often than once per interval, all events in order.

**Independent Test**: a synthetic source appends many messages in several transactions while `watch` runs.

- [x] T013 [US3] Test in `tests/cli.rs`: `watch --interval 0.2`, 50 messages in a series of transactions - all in cursor order, without repeats

## Phase 6: User Story 4 - Deletions by cursor (P3)

**Goal**: `events --after` prints deletions; `events --wait` for MCP.

**Independent Test**: an `events` cursor, a deletion for me and for everyone, `events --after`.

- [x] T014 [US4] `src/main.rs` `events`: deletions from the journal, `--wait` 0-120 with waiting like in `watch`, `--interval`, `--plain` without waiting and without deletions (research R11)
- [x] T015 [US4] Tests in `tests/cli.rs`: `events --after` with `deleted` (`everyone`, `me`, no text); `--limit` in parts; a cursor ahead - a warning; `--wait` gets an event written during the wait and returns at the deadline; `--plain --wait` at once; `--wait` limits

## Phase 7: Polish

- [x] T016 [P] Documentation: `docs/en/index.md`, `docs/ru/index.md` (watching: latency, interval, watchers, deletions in `events`, cursor, `--wait`), `llms.txt`, `AGENTS.md`; `docs/{en,ru}/changes.md` - section 0.7.0
- [x] T017 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; implementation decisions - in research.md
- [x] T018 Check on a live Viber by quickstart.md
  Done 2026-12-23 in a Windows VM (Viber 29.9.2, schema 85, binary from CI of PR #86, `watch --format json --reactions`, chat 4, only test messages). Latency from the action in the UI to the `watch` line: new message 1.5-1.8 s, edit (`edited`, `edit_of` correct) 0.5 s, reaction 0.4 s, deletion for everyone (`deleted_for` = `everyone`) 1.2 s after the click (0.3 s after the last Viber write), deletion for me (`me`) 7 s after the click, of which about 5 s is the Viber "Undo" countdown: 1.3 s from the Viber write to the WAL journal. `events --after` with a cursor from before the test gave the message, the edit, the reaction and both deletions; a cursor ahead - a warning, a cursor of two numbers - exit code 1. Idle for 10 minutes: `watch` used 0.09 s of CPU (0.015% of a core), working set 7 MB; Viber itself writes to the WAL once every 3 minutes: two such writes did not change pages - the cache, the metadata and the journal were not touched, one changed pages (04:40) - the cache and the metadata were written, the journal was not. Observed: a reaction at the moment of writing has `token` 0, Viber sets it later (later in `events` it is already the real one). Not checked here: several watchers and a burst on a live Viber, community cleanup, Linux and macOS.

## Dependencies & Execution Order

- Phase 1 -> Phase 2 (T002 and T003 in parallel, T004, then T005) -> Phase 3 (MVP) -> Phase 4-6 -> Phase 7.
- T006 depends on T002, T004; T008 on T006, T007; T014 on T006, T007.

## Parallel Example

```text
T002 src/journal.rs   |  T003 src/deletions.rs
T009 src/out.rs       |  T016 documentation
```

## Implementation Strategy

1. First the journal and finding deletions during a sync (Phase 2): with them any command sees deletions.
2. Then `watch` and `events` over the cache and the journal (US1, US4), tests of watchers and of a burst (US2, US3).
3. One PR "Watch over the cache (013)" with several commits by phase; the live check - by the owner.
