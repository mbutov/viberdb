# Implementation Plan: Backup comparison

**Branch**: `012-diff` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

`diff OLD [NEW]` opens each source as a history (a backup directory through its manifest, a profile copy
through a cache of its own, a plain file as it is; without NEW the live history), reads the messages of the
query from both and compares them by key (FR-003): new ones, edits (FR-004 content), deletions for
everyone, marks of a backup copy that appeared (FR-012), and messages gone from the new side within its
period (FR-005), not those of a community cleanup (FR-017) nor those only added sources brought (FR-015).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Testing**: the synthetic profile of `tests/backup.rs` (the four kinds of US1, the summary, the refusal of
`--backup`); a live run on the work machine: the copy against the live history gives no difference and
44 215 old messages outside the period or from the merged old backup.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | the sources are opened read-only; only the cache of a profile is written |
| V. Stable output | records of `messages` with `event` and `old_text` |

No violations.

## Design

- `cmd/diff.rs`: `Side` (history, account, state time, the unseen messages of a backup); `compare` builds
  the differences in time order and counts what is outside the period; `--summary` by chat or month with a
  total row. `cmd::accepts("diff")` refuses `--backup`, `--plain` and is not an MCP tool (FR-014).
