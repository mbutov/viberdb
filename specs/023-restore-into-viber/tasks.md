# Tasks: A history of a copy back into Viber

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

- [x] T001 plan.md, tasks.md
- [x] T002 `restore`: the database in memory, the messages, chats, contacts and reactions the profile lacks (US1)
- [x] T003 the checks of the file (FR-008), the steps (FR-009)
- [x] T004 `--dry-run`, the counts as text, TSV and JSON (US2)
- [x] T005 the split chats, `--join-chats` (US3)
- [x] T006 `--chat`, `--since`, `--until`, `--with-deleted` (US4, FR-006)
- [x] T007 tests on 27.x and 29.x, a run of the program on a synthetic profile
- [x] T008 SC-004: the merge of 2026-12-29 repeated
- [x] T009 docs (en, ru), `llms.txt`, `llms.ru.txt`, AGENTS.md, the skill, `changes.md`
- [ ] T010 live, a test account: Viber 29.x opens the file, shows the messages in order, sends and receives, sends nothing old again (SC-002)
- [ ] T011 the same on Viber 27.x (SC-002)
- [ ] T012 live: after `--join-chats` a new message lands in the one chat (SC-003)
