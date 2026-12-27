# Tasks: Chat export

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/cli.md](./contracts/cli.md),
[contracts/export-dir.md](./contracts/export-dir.md), [quickstart.md](./quickstart.md)

**Tests**: required (constitution VI): unit tests of escaping, names and update rules; end-to-end
tests on the synthetic profiles of schemas 69, 83, 85; golden outputs of the summary and the JSON
Lines; no real history.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can be done in parallel (other files, no open dependencies)
- **[Story]**: the user story of spec.md (US1-US4)

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `llms.ru.txt`,
`AGENTS.md`, `docs/{en,ru}/changes.md` under the next version) and golden outputs; before it
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, data-model.md, contracts/, quickstart.md, tasks.md

## Phase 2: Shared pieces

- [x] T002 [P] Move the period rule of 002 FR-024/FR-033 (`Period` in `src/backup/history/merge.rs`)
  into `src/history/deletions.rs` as a pure function over (chat, time) with unit tests; the backup
  uses it, its tests stay green
  (#159)
- [x] T003 [P] `src/history/members.rs`: members of a chat with contact ids and names (from the
  members map of `chats`); `chats` uses it; unit test on the synthetic history
  Done without a new module: `Chat.others` and `Data::contact_name` give the members.
- [x] T004 [P] The safe extension of `attachments --copy-to` (010 FR-012) as a function in
  `src/history/files.rs`, used by `attachments` and the export; the copy name of R5 with unit tests
  (`..`, `/`, control characters, a dangerous extension, no extension)
  The safe extension is `base::paths::extension`; the copy name is `export::files::copy_name`, active
  extensions (html, svg, js, ...) get `.txt`.
- [x] T005 `tests/architecture.rs`: the layer `export` (uses history, store, base)

## Phase 3: User Story 1 - A chat that opens without viberdb (P1)

**Goal**: `export CHAT -o DIR` writes a complete export of one chat.

**Independent Test**: quickstart 1; `tests/export.rs` on the synthetic profiles.

- [x] T006 [US1] `src/export/dir.rs`: the checks of DIR (create private, not inside the profile,
  empty / export of the same account / `--force`), `viberdb-export.json` read and write
- [x] T007 [P] [US1] `src/export/html.rs`: escaping of text and attribute values, the page frame with
  the CSP of R4, `style.css`; unit tests with `<script>`, `"`, `'`, `javascript:` links
- [x] T008 [US1] `src/export/files.rs`: copies of attachments (file or thumbnail) and avatars under
  the names of R5 through `*.part` and rename (R7); counts `files`, `already`, `missing`, `bytes`
- [x] T009 [US1] `src/export/mod.rs`: the run for one chat - messages with reactions from the source,
  the records of data-model (`file_path`, `status`, `sticker_id`), `messages.jsonl`, `export.json`
  Without `sticker_id` (T023).
- [x] T010 [US1] `src/export/pages.rs`: the chat page (picture, members, details, months), the pages
  of months (messages, replies with anchors across months, reactions, marks, event lines, images and
  videos in place), the table of contents
  Without avatars (T022): the pages show initials.
- [x] T011 [US1] `src/cmd/export.rs` and the CLI: options of contracts/cli.md, the summary record in
  three formats, progress and warnings on stderr; `src/mcp` does not list it
- [x] T012 [US1] `tests/export.rs`: layout and permissions, JSON Lines equals `messages --reactions`
  (SC-002), attachment states, the profile guard, the `--force` rule, SC-004 (hostile texts and file
  names), golden summary and JSON Lines on schemas 69, 83, 85
  Unit tests in `src/export/` and golden outputs `tests/golden/profile-{69,83}/export*` (summary, JSON
  Lines, file list).
- [x] T013 [US1] A browser check of the pages (headless Chrome when present, else skipped): no
  requests, no script runs, images shown (R4); note the result for Firefox, Safari, Edge by hand
  Done 2026-12-25 by hand on the export of the golden test (`VIBERDB_EXPORT_KEEP`), Chrome 158 and
  Firefox headless with clean profiles over `file://`: the pages make no request of their own (the net
  log of Chrome has the same requests of the browser itself for the contents page without images as for
  the chat pages), a JPEG of the export shows in both, a `<script>` and an `onerror` put into a copy of a
  page did not run and the image from https was not loaded (CSP); no page has a `<script>`. Safari and
  Edge not checked.

## Phase 4: User Story 2 - Update the export (P2)

**Goal**: a repeated run updates the export without copying again; deleted messages stay marked.

**Independent Test**: quickstart 2; `tests/export.rs` update cases.

- [x] T014 [US2] `src/export/merge.rs`: previous `messages.jsonl` + source -> records (R6): new,
  changed, unchanged, marked deleted under the period rule (T002), outside the period kept; unit tests
  for each case of FR-021
- [x] T015 [US2] Files on update: a file that was `missing`/`thumbnail` and is now on disk is copied
  and the mark goes; an existing copy of the same size is `already` and not written (SC-003)
- [x] T016 [US2] Interruption (R7, SC-006): stale `*.part` removed on start; a test interrupts the
  writing at each stage (a hook in tests) and compares the result of the repeated run
  Done in part: stale `*.part` files are removed and every file is renamed whole; an interruption at
  each stage is not simulated (left for T021, an interrupted live export).

## Phase 5: User Story 3 and 4 - Period, several chats (P3)

- [x] T017 [P] [US3] `--since`, `--until`, `--deleted`: only the messages and files of the period;
  a reply to a message outside the period shows the quote without a link; an empty period warns
- [x] T018 [P] [US4] Several chats in one run; adding a chat to an export keeps the others; the table
  of contents lists all chats of the export; an export of another account is refused

## Phase 6: Sources and documentation

- [x] T019 `--backup DIR`: history, files and avatars of the backup copy, its deletion marks
  (FR-020); `--plain FILE`: no files, `no_profile`, a warning
- [ ] T020 Documentation en and ru (the command, the export directory, privacy of the export),
  `llms.txt`, `llms.ru.txt`, `AGENTS.md` (the layer), `changes.md`

## Phase 6a: Left from US1

- [x] T022 [US1] Avatars (FR-017): the chat picture and the members' avatars into `<id>/avatars/`,
  shown on the pages instead of the initials; from a backup copy with `--backup`
- [x] T023 [US1] `sticker_id` (FR-018): the sticker number in the record (27.x `Messages.StickerID`,
  29.x `Events.Body`), read in `src/viber/sql.rs`

## Phase 7: Live checks (owner)

- [ ] T021 Quickstart 1-4 on the work profile (read-only parts) and on the VM test chat; SC-001 in
  Firefox, Chrome, Safari, Edge; SC-003 on a chat with about 1 GB of attachments; SC-005 timing
  In part 2026-12-27 (a release build of master): SC-005 - a synthetic chat of 10 011 messages without files
  exported in 0.09 s; SC-001 - its month page (10 011 messages, 1.5 MB) opened from disk in headless Chrome in
  0.66 s and headless Firefox in 0.84 s, the browser start included; its only `http(s)` address is the text of
  a link message, never loaded. SC-003 - the work copy has no chat with 1 GB of files (the largest, 52 MB, 98
  files found): the second export copied no file ("already there 98") and took 0.37 s against 2.17 s (5.9
  times faster; copying dominates a larger chat). Edge (the VM, Windows 11): the same page shows whole, and
  headless Edge opens it in 1.37 s with the browser start (3.54 s on its very first start, making a profile).
  Left: Safari (over ssh it asks for an automation permission on the screen of the Mac mini), a chat of 1 GB,
  the interrupted live export.

## Dependencies

T002-T005 before Phase 3; T006-T010 before T011-T013; Phase 3 before Phase 4; Phase 5 and T019 after
Phase 4; T020 with the last code PR; T021 at the end.
