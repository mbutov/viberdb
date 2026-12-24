# Implementation Plan: Chat export

**Branch**: `003-chat-export` (each step is a branch and a PR of its own) | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

`export CHAT... -o DIR` writes the history of one or more chats into a directory that opens in a
browser without viberdb and without a network: a shared table of contents, per chat a subdirectory
named by the chat id with HTML pages by month, a JSON Lines file in the format of `messages`, the
export details, the copies of the attachments and the avatars. A repeated run into the same directory
updates it: new messages and files are added, unchanged files are not written again, a message that
disappeared from the source stays with the mark "deleted in Viber" under the period rule of 002.
`--since`, `--until`, `--deleted`, `--force`, `--backup` and `--plain` work as in the other commands.
The decisions are in [research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: none new (R3: the pages are written by own code with one escaping function;
no template engine).

**Storage**: reads the decrypted copy in the cache, `--plain` or `--backup`; writes only into `DIR`
(the export), never into the profile.

**Testing**: `cargo test`; synthetic histories of schemas 69, 83, 85 (`tests/support/`), golden
outputs of the summary in three formats and of the JSON Lines file; unit tests of the escaping, the
copy names and the update rules; a headless browser check of the pages (no requests, no scripts) in a
test that is skipped without a browser; live profiles - tasks for the owner in [tasks.md](./tasks.md).

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: 10 000 messages without attachments in 5 s (SC-005); a page of a month opens
in 3 s (SC-001); a repeated run without changes copies nothing and is 10 times faster than the first
on 1 GB of attachments (SC-003).

**Constraints**: read only for the profile; the tables and codes of Viber are known only in
`src/viber/`; functions up to 60 lines, cognitive complexity up to 15, files up to about 500 lines.

**Scale/Scope**: chats of hundreds of thousands of messages and gigabytes of files; one account a run.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | the profile is read; `DIR` inside the profile is refused (FR-010) |
| II. Privacy | the export is written only where the owner asked, private (0700/0600, FR-011); copy names carry no names or text (FR-006); the pages load nothing from the network (CSP, R4) |
| III. Data, not instructions | every text of the conversation is escaped and shown as text; no scripts on the pages (FR-007) |
| IV. One binary | no new dependencies, no programs of the OS |
| V. Output | the summary record in text, TSV, JSON Lines (FR-014); the JSON Lines of the export is the `messages` record plus new fields, existing ones unchanged |
| VI. Testability | golden outputs on schemas 69, 83, 85; the update and interruption rules have unit tests |
| VII. Care for the machine | unchanged files are not written again (SC-003); writes through temporary names (FR-013) |
| X. Simplicity | own HTML writer of a few functions; the deletion rule is the one of 002, shared, not copied |

No violations.

## Project Structure

### Documentation (this feature)

```text
specs/003-chat-export/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- quickstart.md
|-- contracts/cli.md
|-- contracts/export-dir.md
`-- tasks.md
```

### Source Code (repository root)

```text
src/
|-- export/             # new layer (uses history, store, base): the export directory
|   |-- mod.rs          # run: chats -> plan -> write; the summary
|   |-- dir.rs          # DIR checks (empty, export, --force, not in the profile), the details file
|   |-- merge.rs        # previous JSON Lines + source -> messages of the export (FR-008, FR-015, FR-021)
|   |-- files.rs        # copies of attachments and avatars, stable names (FR-005, FR-006, FR-017)
|   |-- html.rs         # escaping, page frame with CSP, the style
|   |-- pages.rs        # the table of contents, the chat page, the pages of months
|   `-- tests.rs
|-- history/deletions.rs  # the period rule of 002 FR-024 moved here from backup (shared)
|-- history/members.rs  # members of a chat with names (the edge case "group chat")
|-- cmd/export.rs       # options and output
`-- cli/                # the command in the list
tests/
|-- export.rs           # end to end on synthetic profiles: layout, update, interruption, safety
`-- golden/export/      # the summary and the JSON Lines of an export
```

**Structure Decision**: a new layer `export` next to `backup`: it uses `history` (messages, chats,
attachments, avatars), `store` (the profile path for the guard) and `base`; `cmd/export.rs` only reads
options and prints the summary. `tests/architecture.rs` gets the layer.

## Steps (PRs)

1. The plan and the tasks (this PR).
2. Shared pieces: the period rule into `history` (002 keeps its behaviour), members of a chat with
   names, the stable copy name.
3. US1: `export CHAT -o DIR` - the directory, JSON Lines, details, copies, avatars, the pages, the
   table of contents; the guards (profile, `--force`, private files, temporary names).
4. US2: the update - merge with the previous export, files copied once, the deletion marks.
5. US3 and US4: `--since`, `--until`, `--deleted`; several chats, adding a chat to an export.
6. `--backup` and `--plain`; documentation (en, ru), `llms.txt`, `changes.md`.

## Complexity Tracking

No violations of the constitution.
