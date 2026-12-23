# Implementation Plan: Watching over the cache

**Branch**: `013-watch-cache` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

`watch` and `events` stop keeping their own picture of the history in memory (the last 5000 messages
for comparison) and work only with the account cache from 001. The cache sync itself notices
deletions, whoever runs it: before it writes the changed pages, it takes row numbers from the old
versions of these pages (and from the pages that went to the free list or were cut off), compares
these `Events` rows before and after the write and writes the noticed deletions to the deletion
journal next to the cache. The cursor becomes the triple `EVENT.REACTION.DELETION`; `events --after`
prints new messages, edits, reactions and deletions from the journal, `events --wait` waits for a
new event up to 120 s. Details are in [research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: no new ones; `rusqlite` (bundled) for the deletion journal, `libc` (Unix)
for the closed stdout check.

**Storage**: the account cache from 001 (`<cache>/<phone>.db`, `.db.json`, `.lock`) and a new
deletion journal file `<cache>/<phone>.deleted.db` (SQLite, normal rollback journal).

**Testing**: `cargo test`; synthetic encrypted databases and WAL (`tests/support/sample.rs`) in the
27.x and 29.x layouts; CLI tests with `watch` and `events --wait` processes.

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: an event within 5 s with a 2 s interval (SC-001); a sync after one message -
1-3 pages and one or two queries to a few hundred rows for deletions; waiting - one `stat` of two
files per interval (SC-003).

**Constraints**: the memory of `watch` does not depend on the database size (FR-001); nothing is
written to disk without changes (FR-006); a process does not sync the cache while it has an open
connection to the cache or the deletion journal (POSIX locks, 001).

**Scale/Scope**: databases up to hundreds of MB; deletion journal up to 100 000 records; several
watchers of one account.

## Constitution Check

| Principle | How it is met |
| --- | --- |
| I. Read only | the live files are still only read as bytes; the deletion journal is in the cache, not in the profile |
| II. Privacy | the journal has no text (time, chat, `token`, for whom deleted, event number); 0600, `uninstall` removes it together with the cache; tests are only synthetic |
| III. Data, not instructions | does not change; the documentation still requires starting `watch` only when the owner asks |
| IV. One binary | no new dependencies or processes |
| V. Output | events in three formats; the cursor of three numbers is an incompatible change of 0.7.0 (`changes.md`); TSV of events with fixed columns |
| VI. Testability | deletion tests on both layouts through a real sync of an encrypted database; CLI tests of `events`, `events --wait`, `watch` |
| VII. Care | without changes - not a byte to disk; the journal is written only when a deletion is noticed or on a rebuild; waiting - `stat` once per interval; no background processes |
| VIII. Viber versions | 27.x (schema 69) and 29.x (83, 85): row deletion and code 72 in both layouts |
| IX. Delivery | not affected |
| X. Simplicity | the deletion journal is the only new entity, required by FR-014; the memory of `watch` no longer has a copy of the last messages |

No violations. The cursor `EVENT.REACTION.DELETION` instead of `EVENT.REACTION` is an incompatible
change in the not yet released 0.7.0, an entry in `changes.md`.

## Project Structure

### Documentation (this feature)

```text
specs/013-watch-cache/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- quickstart.md
|-- contracts/cli.md
|-- checklists/requirements.md
`-- tasks.md
```

### Source Code (repository root)

```text
src/
|-- deletions.rs    # new: rows from old versions of changed pages, comparison of Events before and after, community cleanup
|-- journal.rs      # new: deletion journal <phone>.deleted.db - write, limits, read after a position
|-- cache.rs        # the sync calls deletions.rs and writes the journal; SyncReport.deleted; rebuild - comparison or gap
|-- data.rs         # Cursor of three numbers; Recent and recent() go away
|-- watch.rs        # events from the cache and the journal, merge of three sequences, warnings; without Deletions
|-- decrypt.rs      # Session: the key is found once, sync without output to stderr (for watch and events --wait)
|-- main.rs         # watch and events: --interval, --wait, --plain checks, watch loop
|-- out.rs          # TSV with given columns (events of different kinds in one table)
`-- platform.rs     # stdout closed by the reader (Unix: poll)
tests/
`-- cli.rs          # events with deletions, cursors, --wait, watch as a process, several watchers
```

**Structure Decision**: one crate; page parsing and row comparison are in `deletions.rs`, storage is
in `journal.rs`, so that each is tested separately; `cache.rs` only calls them at the right moments
of the sync.

## Complexity Tracking

No constitution violations.
