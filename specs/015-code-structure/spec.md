# Feature Specification: Code structure

**Feature Branch**: `015-code-structure` (steps R0-R9 are separate branches and PRs)

**Created**: 2026-12-23

**Status**: Implemented (2026-12-23)

**Input**: the architecture review of 2026-12-23 and owner decisions: before 003-012, lay out the code in layers
without changing behavior; records are types with a hand-written `json()`; a command is a function from
parameters (a clap struct) to a stream of records; a test checks the layers; size limits and lints are in CI.

## Clarifications

### Session 2026-12-23

- Q: One crate or a workspace? -> A: one crate with layer directories; `tests/architecture.rs` checks
  the direction (owner decision).
- Q: Record types? -> A: `Message`, `Chat`, `Contact` and others with a hand-written `json()`, without serde derive;
  fields "as Viber stores them" (`token`, `reply_to`, `file_size` ...) stay `serde_json::Value`
  (owner decision).
- Q: Command parameters? -> A: clap structs; a command is `run(ctx, &params, sink)` without printing and
  without exiting; MCP (011) parses arguments with the same clap (owner decision).
- Q: Schemas 69/83/85? -> A: the `Layout` enum and SQL fragments in `src/viber/`, not a trait per
  schema (owner decision).
- Q: Golden outputs? -> A: as plain files in `tests/golden/`, rewritten with `VIBERDB_BLESS=1`, without
  a new dependency (owner decision).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Behavior does not change (Priority: P1)

The user and the agent do not notice the refactoring: the same commands, options, outputs in three formats,
stderr messages and exit codes.

**Independent Test**: the golden outputs (R0) of all reading commands in three formats on synthetic
databases of schemas 69, 83, 85 and on a synthetic profile match byte for byte before and after each step.

### User Story 2 - A new feature goes into its own place (Priority: P1)

A developer (agent) of 003-012 adds a command as a file `src/cmd/<name>.rs` with `Params` and `run`, a record -
as a type in `src/history/`, a schema difference - in `src/viber/`; CLI and MCP call one function.

**Independent Test**: `tests/architecture.rs` fails on a dependency that the layer table forbids, and on
a Viber table name in a string literal outside `src/viber/`.

### User Story 3 - Size does not grow out of control (Priority: P2)

CI does not let through a function longer than 60 lines, with more than 5 arguments, with complexity above 15,
`unwrap`/`expect` outside tests, printing outside the program entry point and `#[allow]` without a reason.

**Independent Test**: `cargo clippy --all-targets -- -D warnings` with `[lints]` from `Cargo.toml` and
`clippy.toml`.

### Edge Cases

- A golden output changed: the step explains the reason in the PR; without a reason golden outputs do not change.
- Time and paths in golden outputs: `TZ=UTC`, the temporary directory is replaced with `<TMP>`, the sync time and the
  owner name - with placeholders; golden outputs are checked on Unix (on Windows the time zone is taken from the system).
- `tests/smoke.rs` reads the local Viber profile if there is one: sessions without access to the real
  history skip it (`--skip info_chats_messages`).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The stdout and stderr outputs, exit codes, options and error texts of all commands MUST NOT
  change (except the ones explained in the PR of a step).
- **FR-002**: The code MUST be in one crate in the layers `base`, `viber`, `store`, `history`, `out`,
  `setup`, `cmd`, `cli`; the allowed dependencies are a table in `tests/architecture.rs` and `AGENTS.md`.
- **FR-003**: Viber table names in string literals MUST appear only in `src/viber/` and in
  the exceptions listed in the test with a reason.
- **FR-004**: A command MUST be a file `src/cmd/<name>.rs` with a clap parameter struct and a `run`
  function that gives records and messages to a `Sink` and does not write to stdout/stderr itself.
- **FR-005**: Records MUST have one `json()` method with fields in a stable order and `text()`.
- **FR-006**: The cache locking rule (sync before the connection is opened) MUST be expressed with types:
  `store` gives the path to the synced database, `history` opens it.
- **FR-007**: CI MUST check the lints and limits (4.1-4.2 of the review) and the layer test.
- **FR-008**: There MUST NOT be new dependencies.

### Key Entities

- **Layer**: a directory `src/<layer>/` with allowed dependencies.
- **Record**: a type with `json()` and `text()`; one for all formats and MCP.
- **Sink**: where a command gives records and notes: CLI stdout, an MCP page, capture in tests.
- **Golden output**: a file `tests/golden/<database>/<command>.<format>`.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The R0 golden outputs do not change in steps R1-R9 (or the changes are explained in the PR).
- **SC-002**: `tests/architecture.rs` and clippy with limits are green in CI.
- **SC-003**: `main.rs` has only module declarations and the call `cli::main()`; not a single
  `#[allow(clippy::too_many_arguments)]`.
- **SC-004**: The time of `cargo build --tests` after a change in one file does not grow above 10 s.

## Assumptions

- 002 (`src/backup/`) and 013 (`src/journal.rs`, `src/deletions.rs`) are already in master; they go into
  `store/backup/`, `store/journal.rs`, `store/deletions.rs`.
- MCP (011) is written later; the structure only prepares `Command::run` and `Sink` for it.
- The wording for the constitution (4.5 of the review) is a separate PR after R9; the owner approves it.
