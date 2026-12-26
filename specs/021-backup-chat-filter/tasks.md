# Tasks: A chat filter for the backup copy, and removing what got into it

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: required (constitution VI). Each step is a PR with its docs (en, ru), `llms.txt`,
`llms.ru.txt`, the skill, `changes.md`.

## Phase 1: Plan

- [x] T001 plan.md, tasks.md

## Phase 2: US1-US3 - the filter

- [x] T002 `history/chats.rs`: the kind `community` (`PGType = 3`); `chats --kind community`; the MCP enum;
  golden outputs of communities
- [x] T003 `base/config.rs`: `[backup] kinds`, `include`, `exclude`; unknown kinds refused; parser tests
- [x] T004 `backup/filter.rs`: `ChatFilter` (the rule of FR-002, `describe`), the match of a chat (id, exact
  name, whole phone), notes for a spec that matches nothing or several chats; unit tests
- [x] T005 `backup/history`: `strip` of skipped chats before the merge, no marks for them, empty skipped chats
  removed after it, no member journal for them; unit tests on 27.x and 29.x
- [x] T006 `backup`: the filter per account, files and icons of skipped chats not planned, the content
  fingerprint without them, `AccountEntry::filter`; `--kinds`, `--include`, `--exclude`
- [x] T007 `--add` with the filter: source chats left out, files of messages not taken removed; accounts only
  sources have stripped
- [x] T008 `backup --dry-run`
- [x] T009 integration tests: the filter on a new copy (SC-001), a chat excluded later and included again,
  `--add`, the service writing nothing for a skipped chat (SC-005), no filter = the same copy (SC-002)
- [x] T010 docs (en, ru), `llms.txt`, `llms.ru.txt`, the skill, `changes.md`

## Phase 3: US4 - removing what got into the copy

- [x] T011 `ViberdbOrigin.Source`: recorded by `--add`, carried, added to old histories; `info --backup`
  lists the sources
- [x] T012 `forget`: `--excluded`, `--kind`, `--from-sources`, `--origin`; whole chats (record, members,
  journal, icon); the warning of FR-013; the new options refused with `--export`
- [x] T013 `forget --files-only`, `dropped_files` in the manifest, never planned again
- [x] T014 integration tests with marker texts (SC-004)
- [x] T015 docs (en, ru), `llms.txt`, `llms.ru.txt`, the skill, `changes.md`

## Phase 4: Checks

- [x] T016 live check (counts only): `backup --dry-run` with `kinds = ["direct", "group"]` and `forget --kind
  community --dry-run` (SC-003). Done 2026-12-26 on the copy of the work machine (the laptop was off): the
  filter takes 279 chats (129 458 messages) and skips 15 (633); the copy has 16 communities with 2 546
  messages and 115 files that `forget --kind community` would remove
- [ ] T017 `business`: check the hypothesis on the test account (a business account, a bot); add the kind only
  if it holds
