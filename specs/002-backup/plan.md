# Implementation Plan: History backup

**Branch**: `002-backup` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

`viberdb backup DIR` keeps one constantly updated backup in the directory `DIR`: for each account of the
profile - the decrypted history (a plain SQLite file), message files, thumbnails and avatars, the manifest
(`viberdb-backup.json`) and the backup description (`README.txt`). The history is built from the account
cache (001): the cache pages are copied to a new file, then the following are carried over into it: messages
of the previous history that are no longer in the profile (with the "deleted in Viber" mark or without it, by
the period rule), their reactions, contacts and chats that are not in the profile, and viberdb data (marks,
origin, group membership log). The new history file gets the next generation number; the manifest is
replaced with one rename - this is the commit point, after which the previous generation is deleted. Message
files are copied once, under names made from the message time and token. The global `--backup DIR` opens
the backup history for the reading commands. `backup --check [--repair]` checks the backup against the
manifest. On the schema migration 69 -> 83, the history is migrated by our own queries, and the previous one
is kept as a separate file. Details - [research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: no new crates: `rusqlite` (bundled), `serde_json`, `md-5`, `sha2`,
`tempfile`, `chrono`, `libc` (Unix: `statvfs`, `gethostname`); `windows-sys` gets the
`Win32_Storage_FileSystem` feature (`GetDiskFreeSpaceExW`).

**Storage**: the backup directory `DIR` on a local file system: SQLite history files, message files,
JSON manifest; the source - the account cache (001) and the profile files (read-only).

**Testing**: `cargo test` on Linux, macOS, Windows in CI; synthetic encrypted profiles
(`tests/support/sample.rs`), a synthetic schema 69 database for the migration; live profiles - by
[quickstart.md](./quickstart.md), by the owner.

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: a repeated run without changes on a 100 MB database and 20 000 files - up to 10 s and
without writing to `DIR` (SC-002); a history rebuild - about the time to copy the database plus the
carry-over of lost messages.

**Constraints**: the profile is only read (constitution, I); writing - only to `DIR` and the cache (FR-015);
files 0600, directories 0700 (FR-014); after an interruption at any moment the previous backup is intact
(FR-009); no questions and no terminal (FR-010).

**Scale/Scope**: history up to hundreds of MB per account, tens of thousands of files, several accounts in a
profile.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | How it is met |
| --- | --- |
| I. Read only | the profile is read as bytes (cache 001) and through `stat`/reading of message files and avatars; `DIR` inside the profile - refusal, also with `--force` |
| II. Privacy | the backup is an explicitly requested file (constitution, II); 0700/0600; the key and the machine id are not written (only the key scheme); the stderr of `--check` has paths inside the backup without message text; tests on synthetic data |
| III. Data, not instructions | not affected: the backup does not execute content; backup file names are not taken from chats (FR-020) |
| IV. One binary | no new dependencies; the backup is readable by any SQLite program, the binary is not put into it |
| V. Output | the summary of `backup` and `--check` in text/TSV/JSON Lines; data in stdout, problems in stderr, exit code 1 on error; the new fields `deleted_in_viber`, `deleted_for` only on marked records |
| VI. Testability | tests on synthetic profiles of both layouts (69 and 83) and of the migration 69 -> 83; live profiles - quickstart |
| VII. Care | nothing is written without changes; files are copied once; no background processes |
| VIII. Viber versions | schemas 69, 83, 85; an unknown new schema - a separate file and exit code 1 (FR-026) |
| IX. Delivery | not affected |
| X. Simplicity | one new kind of file (the manifest), no new crates or processes; the 001 cache is reused |

No violations. The new command and the global option are a compatible addition in 0.7.0 (not released yet).

## Project Structure

### Documentation (this feature)

```text
specs/002-backup/
|-- spec.md
|-- plan.md              # this file
|-- research.md          # decisions (Phase 0) and implementation decisions
|-- data-model.md        # backup directory, manifest, viberdb tables in the history
|-- quickstart.md        # check on synthetic data and on live profiles
|-- contracts/cli.md     # backup, --backup, summary, exit codes
`-- tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src/
|-- backup/         # new: the whole 002 feature (implementation decision: a separate directory module for the future split by layers)
|   |-- mod.rs      # backup command (directory, lock, plan, space, manifest commit), open/info for --backup
|   |-- files.rs    # message files and thumbnails, avatars
|   |-- check.rs    # --check, --repair
|   |-- manifest.rs # manifest viberdb-backup.json (read, write through a rename), README.txt
|   |-- history.rs  # account history in the backup - cache copy + carry-over of previous rows, marks, membership log
|   `-- migrate.rs  # migration of the history from schema 69 to 83 by our own queries
|-- cache.rs        # + cache fingerprint (page nonces) for "the history did not change"
|-- data.rs         # + ViberdbDeleted marks in records; Attachments: file and thumbnail separately, lookup in the backup
|-- platform.rs     # + machine name, free space
|-- main.rs         # only argument parsing: backup command, global --backup, FR-004 exceptions; printing
tests/
|-- backup.rs       # new: backup scenarios on a synthetic profile through the binary
`-- support/sample.rs
docs/{en,ru}/       # index.md (backup section), schema.md (viberdb tables), changes.md
llms.txt, AGENTS.md
```

**Structure Decision**: one crate; the backup is three new modules with narrow interfaces (manifest, history,
command) and a schema migration module that is tested separately on a synthetic schema 69 database.

## Complexity Tracking

No constitution violations.
