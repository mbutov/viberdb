# Tasks: Call log

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: required (constitution VI).

## Phase 1: Plan

- [x] T001 plan.md, tasks.md

## Phase 2: Call records (US4, FR-002, FR-006-FR-008)

- [x] T002 `viber::sql`: the duration column on 27.x and 29.x; `content` keeps its 14 columns
- [x] T003 `history::record`: `Call` and the fields of a `call` record; the outcome rule; unit tests
- [x] T004 golden outputs: the call of the fixtures on every schema

## Phase 3: `calls` (US1-US3, FR-001, FR-003-FR-005, FR-009, FR-010)

- [x] T005 `cmd/calls.rs`: the list, the other party, `called_back`, the filters, `--oldest`, `--limit`
- [x] T006 `--summary --by with|chat|month|year`
- [x] T007 `calls` as an MCP tool and with `--backup`, `--plain`
- [x] T008 integration tests: the same calls on 27.x and 29.x (SC-002), `--missed`, `--with`, `--summary`
- [x] T009 docs (en, ru), `llms.txt`, `llms.ru.txt`, `AGENTS.md`, the skill, `changes.md`

## Phase 4: Checks

- [x] T010 live: test calls in the test chat of the VM (29.9.2 Windows) and of the laptop (29.7 Linux); the
  direction, the duration and the outcome against the call log of Viber (SC-001); counts only
  Done 2026-12-27, master build, six calls: VM -> laptop cancelled by the caller, answered (30-31 s),
  declined; laptop -> VM answered (9 s), cancelled; VM -> laptop video, cancelled. Both sides agree on the
  direction, the outcome and the duration with each other and with the call bubbles of Viber; `called_back`
  is right on both. Status 4 is a call made or answered on this device on both platforms (not "every call
  on Windows"), status 6 an incoming call not answered here; a declined call is status 6 like a missed one
  (Viber shows it as missed too); a video call is type 0 like audio, so `call_media` stays null. The time
  is when the call was placed, for an answered incoming call when it was answered (the two sides differ by
  the ringing time); the docs and codes.md say so now.
- [x] T011 `watch` during a call: the `edited` event when Viber changes the record at the end (US4.3)
  Done 2026-12-27 (`watch` on both sides during the six calls): no `edited` event; Viber writes a call once,
  when it ends, already with its duration, so `watch` prints one `message` of type `call` per call.
