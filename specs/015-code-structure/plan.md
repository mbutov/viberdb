# Implementation Plan: Code structure

**Branch**: `015-code-structure` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

The code is laid out in layer directories of one crate without changing behavior. First golden
outputs (R0), then lints (R1), breaking cycles and common helpers (R2), moving files (R3), commands
as `Params` + `run(ctx, &params, sink)` (R4), schema knowledge in `viber/` (R5), splitting `data.rs`
(R6), typed records (R7), data sources (R8), the layer test and rules in `AGENTS.md` (R9).
The basis is the architecture review of 2026-12-23 (sections 3-5).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: no new ones.

**Testing**: `cargo test`; golden outputs `tests/golden.rs` (Unix), synthetic databases of schemas 69/83/85
(`tests/support/history.rs`) and an encrypted profile (`tests/support/sample.rs`).

**Constraints**: golden outputs byte for byte; the cache locking rule (013); `tests/smoke.rs` in this work
runs only with `--skip info_chats_messages`.

## Constitution Check

| Principle | How it is met |
| --- | --- |
| I-IV | behavior does not change |
| V. Output | golden outputs of three formats; the record fields are set in one `json()` |
| VI. Testability | golden outputs on each schema; the layer test in CI |
| X. Simplicity | one crate; two traits (`Record`, `Sink`); schemas are an enum, not a trait |

## Layers

```
main.rs -> cli -> cmd -> history, store -> viber -> base
                   cmd -> out, setup -> base
```

| Layer | Purpose | May depend on |
| --- | --- | --- |
| base | error, paths, platform, interruption, JSON helpers, hashes | - |
| viber | schemas 69/83/85, tables and columns, codes, SQL fragments, migration 69 -> 83 | base |
| store | profile, keys, SEE, WAL, live database, cache, journal and deletions, backup 002, source | viber, base |
| history | records, CHAT parsing, queries, watching, file search in directories, time | viber, base |
| out | `Sink`, `Record`, text/tsv/json | base |
| setup | install, upgrade, uninstall, network, documentation in the binary | base |
| cmd | commands: `Params`, `run` | history, store, out, setup, viber, base |
| cli | argv, global options, exit codes, stdout/stderr | cmd, store, out, base |

## File layout of 002 and 013

- `src/backup/{mod,check,files,manifest,history}.rs` -> `src/store/backup/`; `migrate.rs` (migration
  69 -> 83, knowledge of tables) -> `src/viber/migrate.rs`.
- `src/journal.rs` (the deletion journal next to the cache) -> `src/store/journal.rs`.
- `src/deletions.rs` (comparison of rows before and after the sync, part of the cache sync) -> `src/store/deletions.rs`,
  the table SQL - through `viber`.
- `src/watch.rs`: the cursor and the events after the cursor -> `src/history/follow.rs`; the wait loop -
  `src/cmd/{watch,events}.rs`.

## Steps

See [tasks.md](./tasks.md). Each step is a branch `refactor-r<N>-...`, a PR "Code structure R<N>: ...",
green CI, golden outputs without changes or with an explanation.

## Risks

- text/tsv texts: R0 protects them.
- JSON of a typed record (null versus "", number versus string): fields "as Viber stores them"
  stay `Value`, json golden outputs byte for byte.
- The locking rule: the cache tests and `tests/cli.rs` stay.
- Paths referred to from outside: `release.yml` (`src/platform.rs`), `#[path]` in tests,
  file names in `AGENTS.md`.
