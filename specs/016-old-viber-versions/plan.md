# Implementation Plan: Old Viber versions

**Branch**: `016-old-viber-versions` (each step is a branch and a PR of its own) | **Date**: 2026-12-24 | **Spec**: [spec.md](./spec.md)

## Summary

viberdb reads every Viber Desktop database from Windows 13.9 on: plain SQLite (old and upgraded
profiles), SEE with a page reserve of 12 (new profiles) and SEE with reserve 0 (an open database
converted by the server flag); on Windows it takes the SID key of the profiles made by 21.6-26.0 by
itself (they keep it after updates to 29.x, issue #153); calls of schema 69 and older are printed like
those of 83 and 85; the cache follows a database without nonces by the bytes of its pages and is
rebuilt when the format changes; the backup copy brings an old schema to the newest one. The
decisions are in [research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: `windows-sys` gets the features for the token of the current user and the
string form of its SID (R1); nothing new otherwise.

**Storage**: the live profile is read as bytes (constitution I); the cache as in 001.

**Testing**: synthetic databases of each schema (`13.9.0.2`, 18, 40, 48, 51, 59, 60, 67, 69, 83, 85) in
each format it occurs in (plain, SEE reserve 12, SEE reserve 0), golden outputs; unit tests of the SID
key; live checks in the Windows VM on the kept profiles of each version.

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: a sync of a plain database of 100 MB without changes as fast as one with
nonces (page hashes are compared only for pages whose size or WAL frame changed, R3).

**Constraints**: read only; table names only in `src/viber/`; `unsafe` only in `base/platform.rs`
with a reason.

**Scale/Scope**: databases of hundreds of MB; one account a run.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | plain databases are read as bytes like encrypted ones, never opened with SQLite in place |
| II. Privacy | the SID is used as a key candidate, never printed with the key; `info` names the scheme only |
| IV. One binary | the SID comes from the Windows API (`windows-sys`), no `whoami` or other programs |
| V. Output | calls of schema 69 appear in `messages` as in 83/85 (a change noted in `changes.md`) |
| VI. Testability | every schema in every format it occurs in has a synthetic database and golden outputs |
| VIII. Versions | the table of supported versions in `docs/*/versions.md` is updated with what reads |

No violations.

## Project Structure

```text
src/
|-- base/platform.rs      # the SID of the current Windows user (R1)
|-- store/keys.rs         # username scheme: the SID candidate on Windows; --user takes a SID
|-- store/see.rs          # reserve < 12: the nonce is min(reserve, 12) bytes, zero-padded (FR-012)
|-- store/live.rs         # format of the live file: plain or SEE, its reserve (FR-003)
|-- store/cache/          # sync without nonces by page hashes; rebuild on a format change (FR-009, FR-013)
|-- viber/sql.rs          # calls of schema 69 (Events.Type 1 with Calls) in messages (FR-011)
|-- viber/migrate.rs      # steps from the old schemas to 69 for the backup (FR-005)
tests/
|-- support/history.rs    # the old schemas
`-- golden/               # outputs of each schema and format
```

## Steps (PRs)

1. FR-010: the SID key on Windows (automatic for the current user; `--user S-1-5-...` for a copy).
2. FR-011: calls of schema 69 and older in `messages`.
3. FR-002, FR-003, FR-012, FR-013, FR-009: plain and reserve-0 databases in the store and the cache.
4. FR-004, FR-008: synthetic databases of the old schemas, golden outputs, the table of versions.
5. FR-005: the backup copy migrates an old schema to the newest one.
6. Live checks in the VM (SC-001, SC-002).

## Complexity Tracking

No violations of the constitution.
