# Implementation Plan: Viber database schema documentation for `sql` queries

**Branch**: `014-schema-docs` (each step is a branch and a PR of its own) | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

The plan also covers FR-006 and FR-007 of [016](../016-old-viber-versions/spec.md): the description of
every schema and transition from Viber 13.9 on, and the list of supported Viber versions. Reading the
old schemas (the rest of 016) is not part of it.

## Summary

The documentation of the database grows from one page into four, in English and Russian, on the site,
in `llms-full.txt`, in the new `viberdb docs schema` and in the MCP tool `docs`:

* `schema.md` - the files of a profile, `config.db`, how to tell the schema, the tables and columns of
  schemas 69, 83 and 85 with their meaning, units and links, what `sql` reads, the viberdb tables of a
  backup copy;
* `codes.md` - the codes and flags, each with its source (observed, from the binary, unknown);
* `queries.md` - at most 10 typical query samples, each tested on schemas 69, 83 and 85;
* `versions.md` - the supported Viber versions and schemas, the old schemas (`13.9.0.2`, 18, 40, 48, 51,
  59, 60, 67) and every transition between neighbouring schemas up to 85, in our own words.

Code: code 66 (and 67, 69) is a group service message, not a deleted one; `docs` takes the topic
`schema`; `info` tells a string schema (`13.9.0.2`) and knows which schemas the documentation
describes. Tests: the samples on the synthetic histories, every code viberdb names in the
documentation, the same SQL in both languages. The decisions are in [research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: none new.

**Storage**: the decrypted copy in the cache, `--plain`, `--backup` - read only; the documentation is
in the binary (`build.rs`, `src/setup/bundle.rs`).

**Testing**: `cargo test`; synthetic histories of schemas 69, 83, 85 (`tests/support/history.rs`) with
the tables the samples need; the expected output of each sample in `tests/golden/samples/`; unit tests
of the codes against `docs/{en,ru}/codes.md`; live profiles - tasks for the owner in
[tasks.md](./tasks.md).

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: each sample runs in under 1 s on a 100 MB database (they use the indexes Viber
keeps: `ChatID`, `Token`, `ContactID`).

**Constraints**: no SQL of Viber in the repository (FR-010), synthetic values only (FR-009); the
tables and codes of Viber are known only in `src/viber/`; functions up to 60 lines, cognitive
complexity up to 15, files up to about 500 lines; no new `#[expect]` for size.

**Scale/Scope**: 11 schemas described (`13.9.0.2`, 18, 40, 48, 51, 59, 60, 67, 69, 83, 85), 3 read
(69, 83, 85); 10 samples.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | the samples are SELECT statements through `sql`, which only reads |
| II. Privacy | the documentation has only synthetic values; the research of the owner's profiles stays outside the repository, only its conclusions come in |
| III. Data, not instructions | the samples read texts as data; nothing in the documentation tells an agent to act on a text |
| IV. One binary | the pages are in the binary (`docs schema`, `docs --full`) |
| V. Output | `info` keeps its fields; `schema_version` is a string only for a string schema (R6); `type` of code 66 changes (R5), written in `changes.md` |
| VI. Testability | every sample runs on schemas 69, 83 and 85; every code that viberdb names is checked against the documentation |
| VIII. Support of Viber versions | `versions.md` is the list of supported versions and schemas |
| X. Simplicity | no views, no new dependency (FR-013) |

No violations.

## Project Structure

### Documentation (this feature)

```text
specs/014-schema-docs/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- contracts/cli.md
`-- tasks.md
```

### Source Code (repository root)

```text
docs/{en,ru}/
|-- schema.md            # tables and columns of 69, 83, 85, config.db, what sql reads, viberdb tables
|-- codes.md             # new: codes and flags with their sources
|-- queries.md           # new: the samples
`-- versions.md          # new: supported versions, old schemas, transitions
build.rs                 # the pages of llms-full.txt and of `docs schema`
zensical.{en,ru}.toml    # the navigation of the site
src/
|-- viber/codes.rs       # 66, 67, 69: service; the test against codes.md
|-- viber/schema.rs      # the described schemas, a string schema
|-- setup/bundle.rs      # SCHEMA: the pages of `docs schema`
|-- cmd/docs.rs          # the topic `schema`
`-- cmd/info.rs          # schema_version of a string schema
tests/
|-- support/history.rs   # the columns and tables the samples read (calls, likes, roles)
|-- samples.rs           # new: each sample of docs/en/queries.md on 69, 83, 85
`-- golden/samples/      # new: the expected output of each sample
```

**Structure Decision**: the documentation is Markdown under `docs/`; the code only gains the topic of
`docs`, the corrected codes and the described schemas. The samples are tested by a test of their own
that reads them from the page, so a sample cannot change without its test.

## Steps (PRs)

1. The plan and the tasks (this PR); the decisions of the agent in the Clarifications of the spec.
2. Code 66: a service message, not a deleted one (code, golden outputs, `schema.md`, `changes.md`).
3. US1, US2: `schema.md` and `codes.md` in both languages, `docs schema`, `llms-full.txt`, the test of
   the codes, `info` and the described schemas.
4. US3, 016 FR-006, FR-007: `versions.md` - the supported versions, the old schemas and every
   transition.
5. US1: `queries.md` - the 10 samples and their test on schemas 69, 83 and 85.

## Complexity Tracking

No violations of the constitution.
