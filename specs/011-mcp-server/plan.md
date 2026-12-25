# Implementation Plan: MCP server for agents

**Branch**: `011-mcp-server` (each step is a branch and a PR of its own) | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

`viberdb mcp` is a Model Context Protocol server on stdin and stdout, written over `serde_json` without an
SDK. Its tools are the reading commands (`info`, `chats`, `contacts`, `messages`, `search`,
`attachments` without `--copy-to`, `sql`, `events`, `docs`): the input schema of a tool is made from
the clap `Params` of the command, the arguments are parsed by the same clap `Params`, and the call is
the same `Command::run(ctx, sink)` the CLI makes, with a sink that collects the records of a page. The
global options of the source are given only at the start; a tool may pick another account. A result
starts with a notice that the records are data of the Viber history, has the records (structured and
as JSON Lines, 64-bit ids as strings), the notes of the command and a continuation. Calls run in
threads, a cancellation stops them, a closed stdin ends the server. Details are in
[research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: none new: JSON-RPC over stdio with `serde_json`, threads of `std`, the tool
schemas from `clap` (R1).

**Storage**: the cache of the accounts as the commands use it (001, 013); nothing else.

**Testing**: `cargo test`; unit tests of the protocol (`src/mcp/`); `tests/mcp.rs` runs `viberdb mcp`
on the synthetic histories of schemas 69, 83, 85 and compares every tool with `--format json` of its
command (SC-001); the synthetic encrypted profile for `events --wait` and cancellation; live clients
(Claude Code, MCP Inspector) are tasks for the owner.

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary; the server is a command of it.

**Performance Goals**: `chats` within 0.3 s on a 100 MB database with a current cache (SC-006);
`events` with waiting returns a new message within 5 s (SC-007); idle: no CPU, no writes (SC-004).

**Constraints**: stdout only for the protocol; no history and no key on stderr; read only; no network.

**Scale/Scope**: one client per server process, several calls at once.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | tools are the reading commands only; `attachments` without `--copy-to`; `sql` refuses writes as the command does |
| II. Privacy | stdio only, no port and no network; the rules at connection and in tool descriptions say not to move the history into shared places; nothing of the history on stderr |
| III. Data, not instructions | a notice outside the records starts every result with history; the rules and descriptions say what instructions are; `outgoing` and `forwarded` tell the owner's messages |
| IV. One binary | no SDK, no runtime: `viberdb mcp` is a command of the same binary |
| V. Output | the exception of `viberdb mcp` is in the constitution; records as in JSON Lines (ids as strings, FR-003) |
| VI. Testability | each tool against its command on the synthetic histories of every schema |
| VII. Care for the machine | between calls the server blocks on stdin; it ends with stdin and leaves no process |
| X. Simplicity | no dependency; one layer `mcp` of three files; the same `Command::run` |

No violations.

## Project Structure

### Documentation (this feature)

```text
specs/011-mcp-server/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- contracts/mcp.md
`-- tasks.md
```

### Source Code (repository root)

```text
src/
|-- mcp/
|   |-- mod.rs      # the server: read stdin, dispatch, threads, cancellation, the end with stdin
|   |-- protocol.rs # JSON-RPC: server/discover, tools/list, tools/call; the version; initialize (the earlier era)
|   |-- tools.rs    # tools from the clap Params: schemas, arguments -> argv -> Params, the account
|   `-- sink.rs     # the sink of a call: a page of records, notes, cursor, cancellation
|-- cmd/mod.rs      # Accepts::mcp; accepts by command name
|-- cmd/docs.rs     # --section
|-- cmd/follow.rs   # waiting stops when the call is cancelled
|-- base/error.rs   # Error::Stopped: the reader has what it asked for
`-- cli/mod.rs      # `viberdb mcp` next to the commands
tests/
|-- mcp.rs          # the server against the commands
`-- architecture.rs # the layer mcp: cmd, out, setup, base; cli uses mcp
```

**Structure Decision**: a layer `mcp` beside `cli`: both are entries of the program (constitution:
"the formats of output and the exit codes are set only by the entry of the program"); `mcp` uses
`cmd`, `out`, `setup`, `base`; `cli` uses `mcp` to start it.

## Steps (PRs)

1. The plan and the tasks (this PR), the spec in English.
2. `Accepts::mcp`, `Error::Stopped`, the tools from clap and the server with `tools/list` and
   `tools/call` (US1), tests against the commands.
3. `events` with waiting and cancellation, concurrent calls (US2), `attachments` (US3), `docs
   --section`; documentation.

## Complexity Tracking

No violations of the constitution.
