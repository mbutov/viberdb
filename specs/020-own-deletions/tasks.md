# Tasks: What the owner deleted

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: required (constitution VI). Each step is a PR with its docs (en, ru), `llms.txt`,
`llms.ru.txt`, `changes.md`.

## Phase 1: Plan

- [x] T001 plan.md, tasks.md

## Phase 2: US1 - what I delete does not stay in the copy

- [x] T002 `base/config.rs`: `[backup] keep_own_deletions` (`all` | `none`), `forget_own_deletions_in`
  (a one-line array of chat ids or names); tests of the parser
- [x] T003 `backup/history/merge.rs`: own deletions (FR-001) dropped where the policy says (`Fate::Dropped`),
  old marks of own deletions dropped, no old content for an own message deleted for everyone; unit tests on
  27.x and 29.x
- [x] T004 `backup`: the policy from the config, chat names resolved per account; files of dropped messages
  removed after the commit; VACUUM of the new history; an integration test with a marker text (SC-001);
  golden outputs unchanged (SC-003)
  Done 2026-12-25. The VACUUM is defensive: the synthetic deletions of the tests leave no bytes in free
  pages, so the marker test passes without it; Viber's own file may.

## Phase 3: export

- [x] T005 `export` follows the policy (FR-006)
  Done 2026-12-25: a chat of the list by id or exact name; the item leaves `messages.jsonl` and the
  pages, its copied file is removed, a month page left without messages is removed.

## Phase 4: US2 - forget

- [x] T006 `viberdb forget DIR` with `--chat`, `--since`, `--until`, `--message`, `--deleted-by-me`,
  `--export DIR`, `--dry-run` (FR-004, FR-005); a marker-text test (SC-002)
  In part (2026-12-25): the copy (current and older histories with `secure_delete` and VACUUM, files,
  manifest) and the journal of the cache, `--dry-run`; then `--export DIR` (the chat rewritten from what
  stays, empty month pages removed).

## Phase 5: Docs and live check

- [x] T007 Docs (en, ru), `llms.txt`, `llms.ru.txt`, `AGENTS.md`, `changes.md` (FR-008)
- [x] T008 Live: in the VM test chat, an own message deleted for everyone and one deleted for me leave the
  copy with `none`, a message the other side deleted stays
  Done 2026-12-25 on the Mac mini (Viber 29.9.2, the master build) instead of the VM: with
  `keep_own_deletions = "none"` the copy had the three messages; after the Mac deleted one of its own for
  everyone and one for itself, and the work computer deleted its message for everyone, the next `backup`
  had 73 messages, 1 marked deleted (the other side's, `everyone`), and no file of the copy held a byte of
  the two own texts (`grep -r`).
