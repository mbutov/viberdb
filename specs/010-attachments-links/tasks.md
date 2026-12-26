# Tasks: Attachment and link summaries

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: required (constitution VI).

## Phase 1: Plan

- [x] T001 plan.md, tasks.md

## Phase 2: attachments

- [x] T002 an optional chat, newest first without it; `--type`, `--from`, `--found`, `--missing`, `--deleted`
- [x] T003 the new fields (`chat_id`, `chat`, `file_size`, `disk_size`, `forwarded`, deletion marks) after the
  old ones; `no_profile` with `--plain` (the command takes `--plain` now)
- [x] T004 `--summary --by type|chat|from|month` with a total row; disk bytes of each file once (FR-006)
- [x] T005 `--orphans` (FR-013)
- [x] T006 `--copy-to` without a chat: a directory per chat; private copies; a directory inside the profile
  refused (FR-012)
- [x] T007 tests: the synthetic profile with files, a plain copy, goldens, the MCP schema
- [x] T008 docs (en, ru), `llms.txt`, `llms.ru.txt`, `AGENTS.md`, `changes.md`

## Phase 3: links

- [ ] T009 `cmd/links.rs`: URLs of link messages and of `http(s)://` in texts; `domain`; filters `--chat`,
  `--from`, `--since`, `--until`, `--domain`, `--deleted`; no network
- [ ] T010 `--summary --by domain|chat|from|month`
- [ ] T011 tests on 27.x and 29.x; an MCP tool
- [ ] T012 docs (en, ru), `llms.txt`, `llms.ru.txt`, `AGENTS.md`, `changes.md`

## Phase 4: Checks

- [ ] T013 live (counts only): `attachments --summary` on the laptop and the work machine against the size of
  ViberDownloads
