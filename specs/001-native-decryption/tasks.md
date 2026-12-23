# Tasks: Native decryption of the account database

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md), [quickstart.md](./quickstart.md)

**Tests**: required (constitution, principle VI). The encrypted databases for tests are created by our own code in
the SEE format (R1); no real history is used in tests.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies on unfinished tasks)
- **[Story]**: the user story from spec.md (US1, US2, US3)

## Phase 1: Setup

- [x] T001 Add the dependencies `aes` 0.9 and `ofb` 0.7 to `Cargo.toml` (research R1), update `Cargo.lock`
- [x] T002 Create empty modules `src/see.rs`, `src/wal.rs`, `src/live.rs`, `src/cache.rs` and include them in `src/main.rs`

## Phase 2: Foundational (blocks all user stories)

- [x] T003 [P] The SEE page format in `src/see.rs`: the AES key from the candidate bytes (data-model.md `Key`, the prefixes `aes128:`/`aes256:`, repeat up to the length), page decryption and encryption (data-model.md `Page`: IV = page number LE32 + nonce, page 1 with open bytes 16-23), the key check on page 1; unit tests: encryption there and back, a wrong key, a reserve smaller than 12 - an error, page sizes 512-65536
- [x] T004 [P] The WAL journal in `src/wal.rs` (data-model.md `WalFrame`): the header, salt, the checksum chain (both byte orders), frames up to the last commit, the last version of each page, the database size after commit; tests: several transactions, an unfinished tail, frames of a past generation, a damaged checksum, an empty journal
- [x] T005 Test data in `src/see.rs` (`#[cfg(test)]`) and `tests/support/`: from a plain SQLite database, make an encrypted one in the SEE format (with reserve 12) and a WAL journal with given transactions (depends on T003, T004)
- [x] T006 Reading the live files in `src/live.rs` (data-model.md `LiveDatabase`): the header (page size, reserve), the effective page (WAL or file), the page nonces, the consistency check by size and modification time, up to 5 attempts (research R5); tests: the files change during the read, the WAL made the database smaller
- [x] T007 The account cache in `src/cache.rs` (data-model.md `Cache`, `SyncReport`): creation by full decryption, sync by nonce (research R4), growth and truncation, the cache header (bytes 18-19 = 1, the change counter), the metadata and the `syncing` mark (R7), the account lock and the exclusive SQLite lock for the time of the write (R6), permissions 0700/0600; tests: only the changed pages are rewritten, an interrupted sync leads to a rebuild, a reader does not see half of a sync

**Checkpoint**: the decryption, journal, live files and cache modules work and are tested on synthetic databases.

## Phase 3: User Story 1 - History without an installed Viber (P1) - MVP

**Goal**: all query commands work from the cache without Viber.

**Independent Test**: `cargo test` on a synthetic profile (config.db + encrypted viber.db + WAL); on the work
machine without `/opt/viber` in the search path: `viberdb chats`, `messages`, comparison with the reference of the Viber driver.

- [x] T008 [US1] Key search in `src/decrypt.rs`: the candidates `--key`, `machine-id`, `username` are checked on page 1 through `see` (research R2); the message "no key opened" with the list of schemes and a hint (contracts/cli.md)
- [x] T009 [US1] Rework `decrypt()` in `src/decrypt.rs` to use `cache.rs`: opening the cache before a query, `--refresh` recreates the cache (FR-015), an answer from the previous cache with a warning after 5 failed reads (Clarifications), format and damage errors (contracts/cli.md)
- [x] T010 [US1] The `info` fields in `src/main.rs`: remove `viber_dir`, `viber_found`, `viber_downloaded`, `unsee`; add `cache`, `synced`, `sync` (contracts/cli.md)
- [x] T011 [P] [US1] Command tests on a synthetic profile in `tests/cli.rs`: `chats`, `messages`, `search`, `info` without Viber; a database change between runs (the new message is visible, the sync rewrote few pages); the previous-cache warning
- [x] T012 [US1] A check on live Linux profiles (work machine 27.3, laptop 29.7) by quickstart.md: a match with the reference of the Viber driver by tables and row counts
  Done 2026-12-23 on the work machine (27.3, schema 69): the cache matched the decryption by the Viber driver on all 17 tables (row counts and hashes), integrity_check = ok. The laptop (29.7) was not available; schema 83/85 was checked in the VM (T014).

**Checkpoint**: MVP - the history is read without Viber on Linux.

## Phase 4: User Story 2 - Profile copy and an old backup (P2)

**Goal**: a copy of a profile opens with the id of the source machine.

**Independent Test**: a copy of a profile on another machine, `--profile <copy> --machine-id <id>`; a `machine-id` file in the copy.

- [x] T013 [P] [US2] Tests in `tests/cli.rs`: a copy of a synthetic profile with `--machine-id` and with a `machine-id` file inside; without an id - an error with a hint
- [x] T014 [US2] A check on the Mac mini (a profile from a backup in a temporary directory) and in the Windows VM (a live profile) by quickstart.md
  Done 2026-12-23: the Windows VM (29.9.2, schema 85, WAL 289 frames) - 15 tables matched the decryption by the Viber driver; a copy of the Mac mini profile from a backup (schema 85) opens with `--machine-id` (IOPlatformUUID), without it - an error with a hint; integrity_check = ok.

## Phase 5: User Story 3 - Decrypted copy to a file (P3)

**Goal**: `decrypt -o FILE` writes the synced cache to a file.

**Independent Test**: `viberdb decrypt -o history.db`, then `pragma integrity_check`.

- [x] T015 [US3] `decrypt -o` in `src/decrypt.rs`: a cache sync and a sequential copy to a temporary file next to the target (0600), then a rename; target checks: inside the profile - refused even with `--force`, a directory - refused, an existing file that is not SQLite - only with `--force` (contracts/cli.md, research R8)
- [x] T016 [P] [US3] Tests in `tests/cli.rs`: a file inside the profile - refused; non-SQLite without `--force` - refused; permissions 0600; `integrity_check` = ok

## Phase 6: Removal of the old path and completion

- [x] T017 Remove `unsee/`, the embedded helper (`build.rs`, `src/bundle.rs` - keep only the documentation), `src/fetch.rs` and `get-viber`, `build-helper`, `src/viber.rs`, `--viber-dir`/`VIBER_DIR`, the search for Viber and the driver in `src/platform.rs`, `--max-age`/`VIBERDB_MAX_AGE`; the dependencies `tar`, `flate2`, `liblzma` (research R9, FR-010, FR-015)
- [x] T018 [P] CI: `.github/workflows/release.yml` without the Qt and helper build; `.github/workflows/test.yml` without the helper step; remove `tests/export.rs`
- [x] T019 [P] Documentation: `docs/en`, `docs/ru` (install without Viber, the cache, `info`), `llms.txt`, `AGENTS.md`, `context7.json`; `docs/{en,ru}/changes.md` - the 0.7.0 section (incompatible changes: removed commands and options)
- [x] T020 Measurements by quickstart.md: `--refresh chats` up to 1 s and a repeated `chats` up to 0.2 s on a 100 MB database (SC-003, SC-006); one message - no more than 1% of the pages rewritten (SC-004)
  Done 2026-12-23 on a 70 MB database (work machine): `--refresh chats` 0.2 s, `chats` with an up-to-date cache 0.115 s, `messages` in the largest chat 0.14 s, `search` 0.34 s; 1% of the pages per message - a synthetic test (1-3 pages).
- [x] T021 100 runs of `messages --last 5` during a chat from the VM (SC-005)
  Done 2026-12-23 in the VM: 100 runs of `messages 4 --last 3` while 5 messages were sent - 100 successful, 0 errors, no lag warnings; Viber worked without errors, all 5 messages are visible.
- [x] T022 Version 0.7.0 in `Cargo.toml`, `uninstall` removes the cache (FR-011), a check with `cargo clippy`, `cargo fmt`, MSRV 1.89

## Done earlier

- [x] FR-016, FR-017: `sql` only reads - PR #82

## Dependencies & Execution Order

- Phase 1 -> Phase 2 -> Phase 3 (MVP) -> Phase 4 and Phase 5 (independent of each other) -> Phase 6.
- In Phase 2: T003 and T004 in parallel; T005 after them; T006 after T003-T005; T007 after T006.
- T017 only after US1-US3 work without `viberdb-unsee`.

## Parallel Example

```text
T003 src/see.rs   |  T004 src/wal.rs
T011 tests/cli.rs |  T013 tests/cli.rs (different tests, one file - one after another on merge)
T018 CI          |  T019 documentation
```

## Implementation Strategy

1. MVP: Phase 1-3, a check on Linux, then the other platforms (US2) and `decrypt -o` (US3).
2. Removal of the old path (T017) - as a separate commit in the same branch, after green tests.
3. Branch `001-native-decryption`, one PR with several commits by phase; release 0.7.0 after the check on three platforms.
