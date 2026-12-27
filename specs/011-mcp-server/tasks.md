# Tasks: MCP server for agents

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/mcp.md](./contracts/mcp.md)

**Tests**: required (constitution VI): unit tests of the protocol and the tools, `tests/mcp.rs` with the
server against the commands on the synthetic histories of schemas 69, 83, 85; no real history.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can be done in parallel (other files, no open dependencies)
- **[Story]**: the user story of spec.md (US1-US3)

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `AGENTS.md`,
`docs/{en,ru}/changes.md` under 0.7.0); before it `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, data-model.md, contracts/mcp.md, tasks.md; the spec and its checklist
  in English; the decisions of the agent in Clarifications

## Phase 2: Foundational

- [x] T002 `src/cmd/mod.rs`: `Accepts::mcp`, `accepts(name)` for a command by its name, `Command::name`
- [x] T003 `src/base/error.rs`: `Error::Stopped` (the reader has what it asked for); `cli` takes it as
  success
- [x] T004 `tests/architecture.rs`: the layer `mcp` (cmd, out, setup, base), `cli` may use `mcp`

## Phase 3: User Story 1 - Reading and searching the history with tools (P1) - MVP

**Goal**: `viberdb mcp` lists the reading tools and answers `tools/call` with the records of the
command.

**Independent Test**: `tests/mcp.rs`: start `viberdb --plain <history> mcp`, `server/discover`,
list the tools, call each with the arguments of a golden case, compare the records with
`--format json` of the command (ids as strings).

- [x] T005 [US1] `src/mcp/protocol.rs`: JSON-RPC lines, `server/discover`, the version of each
  request (R1), errors -32600/-32601/-32602/-32022; `initialize` refused with -32602 (owner decision
  2026-12-23: only 2026-07-28)
- [x] T006 [US1] `src/mcp/tools.rs`: tools and their input schemas from clap (R2), arguments -> argv
  -> `Command`, `account`, `page`, `offset`, `copy_to` refused
- [x] T007 [US1] `src/mcp/sink.rs`: the page, notes, lines, cursor, ids as strings, `Stopped` (R3-R5)
- [x] T008 [US1] `src/mcp/mod.rs`: the loop over stdin, calls in threads, answers under a lock, the end
  with stdin; `src/cli/mod.rs`: the command `mcp`
- [x] T009 [US1] the rules (`instructions`) and the tool descriptions (R7); the notice of results
- [x] T010 [US1] `tests/mcp.rs`: only 2026-07-28 (`server/discover` with the rules, the server info
  and the capabilities; `initialize`, a request without the version and an earlier version refused),
  tools/list (only reading tools, `readOnlyHint`), each tool
  against its command on schemas 69, 83, 85 (SC-001), pages and `next`, an ambiguous chat as a tool
  error and the server going on, a record with an instruction-like text only inside `text` (SC-005)

## Phase 4: User Story 2 and User Story 3 - New since last time; files (P2, P3)

- [x] T011 [US2] `src/cmd/follow.rs`: waiting looks at `closed()` every 100 ms; `events` as a tool with
  `wait`, `cursor` and `next: {"after": ...}` (R4)
- [x] T012 [US2] cancellation (`notifications/cancelled`) and concurrent calls; tests: a call with
  `wait` cancelled returns at once, two calls at once, the end of stdin during a wait
- [x] T013 [US3] `attachments` as a tool: `copy_to` left out of its schema and refused (unit test and
  `tests/mcp.rs`); the records are those of the command (`tools_give_the_records_of_their_commands`
  compares the other tools; `attachments` needs a profile and is covered by the same code path)
- [x] T014 `docs --section TITLE` (R8); the tool `docs`
- [x] T015 docs: `docs/{en,ru}/index.md` (a section "MCP server": start, client settings, tools,
  results, rules), `llms.txt`, `AGENTS.md`, `changes.md`

## Phase 5: Checks on the owner's machines (left open for the owner)

- [x] T016 Claude Code and MCP Inspector on Linux, macOS and Windows: connect, `chats`, `messages`,
  `search`, `events` with `wait` 30 s while a message is sent from the phone (SC-003, SC-007, SC-008)
  In part (2026-12-25, Linux, the work profile): Claude Code 2.1.328 connects (2026-07-28); MCP Inspector
  2.20.0 (`--cli`) speaks 2025-11-25 (`initialize`) and, since T020, lists the tools and gets `chats` (a
  page of 100, `next` offset 100); before T020 it could not connect. macOS (the Mac mini, a build of
  master, no account): MCP Inspector 2.20.0 speaks 2025-11-25, 9 tools, `docs` answers; Claude Code
  2.1.277 also opens with `initialize` 2025-11-25 and connects, so Claude Code before about 2.1.3xx could
  not use viberdb before T020. Windows (the VM, a build of master): MCP Inspector 2.20.0, 9 tools, `chats`
  gives the 7 chats of the test account. `events` with `wait` while a message comes: done 2026-12-27 on
  Linux (the laptop, 29.7, over `viberdb mcp`: the call with `wait` 30 returned the message from the VM about
  2 s after it came, with the notice) and on Windows (the VM, 29.9.2, `events --wait 30`, the same code: the
  own message about 1 s after it was sent). macOS done 2026-12-27 (the Mac mini, Viber of account ...851, a
  build of the branch of #254, over `viberdb mcp`): the call with `wait` 30 in the test chat returned, about
  1 s after the message came, the one event (an own text message sent from the VM, the same account), with
  the notice.
- [x] T017 1000 calls of all tools on a copy of a profile with Viber stopped: the files of the profile
  are the same byte for byte, no file outside the cache (SC-002)
  Done 2026-12-23, Linux, a copy of the work profile (Viber stopped): 1000 calls of info, chats, contacts,
  messages, search, events; 0 errors; all 433 files of the profile byte-identical; median chats 113 ms,
  messages 302 ms, search 223 ms; stdin closed - exit at once, code 0.
- [x] T018 10 minutes idle: CPU below 0.1% of a core, no writes; closing stdin ends the process within
  1 s (SC-004); `chats` within 0.3 s on the largest account (SC-006)
  Done 2026-12-25 on the work computer (131 124 events): 600 s idle after the first calls, CPU 0.00 s
  (0.000% of a core), 0 bytes written to disk, no write calls; stdin closed, exit 0 after 0.001 s; `chats`
  (all 294) 0.15 s warm.
- [x] T019 Check that each client speaks 2026-07-28 (R1); Claude Code 2.1.328 does (2026-12-23). Since
  T020 a client of the earlier revisions connects too, so the question is moot: Claude Code 2.1.328
  speaks 2026-07-28; Claude Code 2.1.277, MCP Inspector 2.20.0 and Glama's `mcp-proxy` 6.9.0 speak
  2025-11-25; all work (2026-12-25).
- [x] T020 The earlier era (owner decision 2026-12-25, R1): `initialize` 2024-11-05 to 2025-11-25 selects it
  for the process; `ping`; the results without the fields of 2026-07-28; tests in `protocol.rs` and
  `tests/mcp.rs` (`the_earlier_revisions_after_initialize`); checked through `mcp-proxy` 6.9.0 of Glama

## Dependencies & Execution Order

- Phase 1 -> Phase 2 -> Phase 3 (MVP) -> Phase 4 -> Phase 5.
- In Phase 3: T005, T006, T007 in parallel, then T008, T009, T010.
