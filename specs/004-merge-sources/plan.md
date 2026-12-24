# Implementation Plan: One history from several sources

**Branch**: `004-merge-sources` (each step is a branch and a PR of its own) | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

`backup DIR --add SOURCE...` updates the backup copy from the profile, as `backup DIR` does, and in the
same run merges other sources into it: a profile copy (with its `machine-id`), another backup copy, a
decrypted SQLite file. Each source account goes into the history of the same account. A source adds
what the copy lacks and fills content the copy lost (deleted for everyone, marked deleted), never
marks anything deleted, and never overrides what the copy saw in the profile. Files and avatars come
from any source that has them, stored once. The copy stays a normal 002 backup. The decisions are in
[research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: none new.

**Storage**: the backup directory of 002 (histories `history-N.db`, `manifest.json`, files); sources
are read only (a profile through its cache, a backup copy and a plain file directly, read-only).

**Testing**: `cargo test`; synthetic profiles and backups of schemas 69, 83, 85 (`tests/backup.rs`,
`tests/support/`), the cases of the spec (old copy + profile, two machines, a deleted message with
content elsewhere, edits, times that differ, accounts that differ); golden summaries; live checks with
the owner's two machines of one number (work computer and laptop) - tasks for the owner.

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: adding a source of the size of the profile takes no longer than a first
backup of it; adding the same source again changes nothing and copies no files (FR-015).

**Constraints**: read only for sources and the profile; the tables of Viber only in `src/viber/`;
functions up to 60 lines, files up to about 500 lines.

**Scale/Scope**: histories of hundreds of thousands of messages; a few sources a run.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | sources are opened read-only; only `DIR` and the cache are written (FR-016) |
| II. Privacy | the copy stays private (002); sources are not copied whole, only merged |
| V. Output | the summary of `backup` gets the counts of each source; existing fields unchanged |
| VI. Testability | every merge rule of the spec has a synthetic case; golden summaries |
| VII. Care for the machine | a source already added with no changes writes nothing (FR-015) |
| X. Simplicity | the merge of 002 (sides, mapping, carry) is reused with a mode for sources, not copied |

No violations.

## Project Structure

```text
src/
|-- backup/sources.rs        # new: what a SOURCE is (profile copy, backup copy, plain file), its accounts
|-- backup/history/merge.rs  # a mode "added source": no deletion marks, content fills, origin 0
|-- backup/history/sides.rs  # mapping of contacts and chats (reused), the direct chat by phone or MID
|-- backup/history/edits.rs  # new: which version of a message wins (FR-008, FR-009)
|-- backup/files.rs          # files and avatars from a source, stored once by md5
|-- backup/manifest.rs       # the sources added (path, kind, time), for the summary and FR-015
`-- cmd/backup.rs            # --add SOURCE...
tests/
`-- backup.rs                # the cases of spec 004
```

## Steps (PRs)

1. The plan and the tasks (this PR).
2. US1 core: `--add` with one backup-copy source of the same schema: messages the copy lacks are added
   (origin "source"), nothing is marked deleted, FR-015.
3. Content rules: deleted-for-everyone and marked messages get content from a source (FR-009), the
   later edit wins (FR-008), times stay (FR-010, the warning), reactions (FR-026).
4. Kinds of sources: a profile copy (its cache, `machine-id`), a plain file; schemas that differ
   (migration of 002 FR-026); accounts that differ (FR-004); no profile on the machine (FR-024).
5. Files and avatars from sources (FR-011, FR-025); the membership log of a source backup.
6. US2 live: work computer + laptop of one number; docs (en, ru), `llms.txt`, `changes.md`.

## Complexity Tracking

No violations of the constitution.
