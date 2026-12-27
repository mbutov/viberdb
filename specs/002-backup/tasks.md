# Tasks: History backup

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md), [quickstart.md](./quickstart.md)

**Tests**: required (constitution, VI); synthetic profiles only (`tests/support/sample.rs`).
`backup --add` (004) is not part of this feature.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies on unfinished tasks)
- **[Story]**: a story from spec.md (US1, US2, US3) or a requirement (FR-xxx) for the phases after the stories

## Phase 1: Setup

- [x] T001 Empty modules `src/backup.rs`, `src/manifest.rs`, `src/history.rs`, `src/migrate.rs`, wire them in `src/main.rs`; the `Win32_Storage_FileSystem` feature of `windows-sys` in `Cargo.toml`

## Phase 2: Foundational (blocks all stories)

- [x] T002 [P] Manifest in `src/manifest.rs` (data-model.md `Manifest`, `Manifest.accounts`, `Manifest.files`): read, write through a temporary file and a rename (0600, `fsync`), README.txt (English and Russian, rewritten only when the text changes); tests: round trip, a token greater than 2^53 without loss, a damaged manifest - error
- [x] T003 [P] Machine name and free space in `src/platform.rs` (`gethostname`, `statvfs`; Windows - `COMPUTERNAME`, `GetDiskFreeSpaceExW`); test: the space in the temporary directory is greater than 0
- [x] T004 [P] Cache fingerprint in `src/cache.rs` (research R3): SHA-256 of the page nonces under the account lock, and the file fingerprint; test: the same for a cache and its copy, different after a Viber write
- [x] T005 Backup directory in `src/backup.rs` (data-model.md `BackupDir`): checks of `DIR` (does not exist, inside the profile, foreign non-empty without `--force`), modes 0700/0600, lock `.viberdb-backup.lock` (`try_lock`, taken - exit code 1); tests for each refusal

**Checkpoint**: manifest, directory and fingerprint are ready.

## Phase 3: User Story 1 - History that outlives the machine (P1) - MVP

**Goal**: `backup DIR` from cron writes the history of each account, the manifest and the backup description; `--backup DIR` reads it.

**Independent Test**: `tests/backup.rs`: a synthetic profile, `backup DIR`, then without the profile and
with a different machine id `--backup DIR chats|messages|search` give the same output as the profile.

- [x] T006 [US1] Account history in `src/history.rs` (research R2): copy of the cache (`cache::copy_to`) to a temporary file in `DIR/<phone>/`, deletion of triggers, viberdb tables (data-model.md `History`), message counter; test: the history opens without a key, `integrity_check` ok
- [x] T007 [US1] Command `backup DIR` in `src/backup.rs` and `src/main.rs` (contracts/cli.md): check of the caches of all accounts before writing, plan, space check, generation `history-<N+1>.db`, manifest (commit), deletion of the previous generation, summary in `--format` (data-model.md `Summary`), `--account`, `--no-files`; without profile changes nothing is written (R3)
- [x] T008 [US1] Global `--backup DIR` in `src/main.rs` (research R11): account selection, FR-004 exceptions (`decrypt`, `watch`, `events`, `backup`; `--backup` with `--plain`), `info` from the manifest (FR-031)
- [x] T009 [P] [US1] Tests `tests/backup.rs`: first backup (exit code 0, summary, modes), reading without the profile (SC-001), a repeated run without changes writes nothing (SC-002), a new message - a new generation, `DIR` does not exist / inside the profile / foreign without `--force` / with `--force`, a second run during the first, the key did not fit - the backup does not change, `--backup` exceptions

**Checkpoint**: MVP - history backup from cron and reading it.

## Phase 4: User Story 2 - Media and message files (P2)

**Goal**: message files, thumbnails and avatars in the backup, each one once.

**Independent Test**: `backup DIR`, two new files, `backup DIR`: only they are copied;
`--backup DIR attachments <chat> --copy-to out` gets them out.

- [x] T010 [US2] `src/data.rs`: `Attachments` - file and thumbnail separately; lookup of files in the backup by the manifest (message key)
- [x] T011 [US2] Message files in `src/backup.rs` (research R7, FR-020): message key, names `files/YYYY-MM/...` (UTC), skip already copied ones without a lookup, not fully downloaded (size), MD5 during copying, `missing_files`, `Manifest.files` entries
- [x] T012 [US2] Avatars (FR-028): `Avatars/<DownloadID>`, `Icons/<IconID>.jpg`, a new file of the same contact is added, the previous one stays
- [x] T013 [US2] `--backup`: `attachments`, `messages --files` - paths inside the backup
- [x] T014 [P] [US2] Tests `tests/backup.rs`: files and thumbnails are copied, not read again, a file deleted from the machine stays, a not fully downloaded one is not copied, a missing one is in the summary, avatars, `--no-files`, `attachments` from the backup

## Phase 5: User Story 3 - Check and repair (P3)

**Goal**: `backup --check [--repair] DIR` (FR-019).

**Independent Test**: damage a backup file - `--check` exit code 1 and the path in stderr; `--repair` removes the extra files of an interrupted run.

- [x] T015 [US3] `--check` in `src/backup.rs` (research R9, data-model.md `CheckReport`): manifest, histories (`quick_check`, size, MD5), files (presence, size, MD5), extra files
- [x] T016 [US3] `--repair`: deletion of extra files, copying again from `source` with a size and MD5 check
- [x] T017 [P] [US3] Tests: an intact backup - 0; a changed and a deleted file - 1 and the paths; an interrupted run (extra files and generation) - `--repair` removes them, then 0; a missing file that is on the machine is restored

## Phase 6: "Deleted in Viber" marks (FR-006, FR-022 - FR-024, FR-027, FR-033)

**Goal**: the previous history is not lost; deleted items are marked.

**Independent Test**: delete a message for me and for everyone in a synthetic profile, `backup`: both stay
with the previous text and `deleted_for` `me`/`everyone`.

- [x] T018 Carry-over of the previous history in `src/history.rs` (research R4): matching of contacts and chats, messages by token, carry-over of lost ones with numbers (their own or negative), replacement of code 72 with the previous content
- [x] T019 Marks: the period rule (FR-024, time > 0), communities (FR-033), `ViberdbOrigin` (FR-030, 004 FR-023), a reappearance removes `me`
- [x] T020 Records: `deleted_in_viber`, `deleted_for` in `src/data.rs` (FR-023)
- [x] T021 An account outside the profile stays unchanged (FR-027), a new account is added
- [x] T022 [P] Tests (unit tests in `src/history.rs` for both layouts and `tests/backup.rs`): deleted for me, for everyone, outside the period after a "reinstall" (new numbers), community cleanup, empty profile, reappearance, account outside the profile

## Phase 7: Group membership log (FR-029)

- [x] T023 `ViberdbMembers` in `src/history.rs` (research R6): `joined`/`left` on update, the first backup and chats outside the profile without changes
- [x] T024 [P] Tests: a member joined, left (stayed in `Contact`), the first backup is empty

## Phase 8: Reactions (FR-032)

- [x] T025 Reactions in `src/history.rs`: as in the profile; for carried-over messages - the previous ones (27.x `Type = 3`, 29.x `Reactions`)
- [x] T026 [P] Tests: a removed reaction disappeared, a reaction to a deleted message stayed (both layouts)

## Phase 9: Schema migration (FR-025, FR-026)

- [x] T027 `src/migrate.rs`: migration 69 -> 83 by our own queries (research R10), without Viber SQL; test on a synthetic schema 69 database with all edge cases of the research (call without `Calls`, sticker, voice message, topic, likes, emoji, status 128, like without a chat)
- [x] T028 `src/backup.rs`: profile newer than the backup - `previous/` and migration of the backup; profile older - migration of the cache copy; `schema_changes` in the manifest; `ViberdbOrigin.Schema`
- [x] T029 Unknown schema: `unsupported/`, manifest entry, exit code 1, the history does not change
- [x] T030 [P] Tests `tests/backup.rs`: backup 69, profile 83 - migration, `info --backup` shows it; unknown schema 90

## Phase 10: Polish & Cross-Cutting Concerns

- [x] T031 [P] Documentation: `docs/{en,ru}/index.md` (backup section), `docs/{en,ru}/schema.md` (viberdb tables, schema migration), `docs/{en,ru}/changes.md` (0.7.0), `llms.txt`, `AGENTS.md`
- [x] T032 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`; research.md "Implementation decisions"
- [x] T033 Check on live profiles by quickstart.md (owner)
  Partly 2026-12-23, work machine (27.3, schema 69): first `backup` - 15.8 s, exit code 0, stderr empty, history of 130 thousand messages and files of 163 MB; the output of `chats --all`, `contacts`, `messages` of the largest chat and `search` from the backup matched the output from the profile (hashes); repeated run - 1.3 s, nothing changed in the directory; modes 0700/0600; `--check` - 0, after damaging a file - 1, `--repair` restored it, `integrity_check` = ok. Not checked then: migration 69 -> 83 on the laptop backup (laptop not available), deletion marks in the VM.
  The migration 69 -> 83 was checked on 2026-12-25 with spec 004 T017 (a copy in 69 taken up to 83 by the
  laptop's copy). Deletion marks done 2026-12-27 on the VM (Windows 11, Viber 29.9.2, schema 85, account
  ...851, a build of master): `backup`, two own messages in the test chat, `backup`, one deleted "for myself"
  and one "for me and" the other person in Viber, `backup` again: both stay in the copy with their text, marked
  `deleted_for` `me` and `everyone`, the time noticed set.

## Dependencies & Execution Order

- Phase 1 -> Phase 2 -> Phase 3 (MVP).
- Phase 4 and Phase 5 - after Phase 3, independent of each other (Phase 5 also checks files if Phase 4 is done).
- Phase 6 -> Phase 7, Phase 8 (they use the matching of contacts, chats and messages from T018).
- Phase 9 - after Phase 6 (the migration runs before the carry-over).
- Phase 10 - at the end; the documentation of each phase goes together with it.

## Implementation Strategy

MVP - Phase 1-3: history backup from cron and reading it. Then files (US2), check (US3), deletion
marks, membership log, reactions, schema migration. Each phase is brought to green tests and a commit.
