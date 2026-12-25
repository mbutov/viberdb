# Implementation Plan: What the owner deleted

**Branch**: `020-own-deletions` (each step a branch and a PR) | **Date**: 2026-12-25 | **Spec**: [spec.md](./spec.md)

## Summary

The merge of a backup history already tells a lost row (marked `me`) from a message deleted for everyone
(`everyone`); a deletion is the owner's when the row is lost or when the message deleted for everyone is
the owner's own (outgoing). With `[backup] keep_own_deletions = "none"`, or in the chats of
`[backup] forget_own_deletions_in`, such a message is not carried into the new history (and an old mark
of one is dropped too); its copied files leave the copy after the manifest is committed, and the new
history is vacuumed so that free pages (also those Viber left in its own file) keep no text. `viberdb
forget` removes chosen messages from the copy, its older histories, the cache journal and named exports.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Storage**: the config (`base/config.rs`, a small TOML reader) gets the two keys; one-line arrays of
quoted strings and integers are read for `forget_own_deletions_in`.

**Testing**: unit tests of the merge on 27.x and 29.x; integration tests with a marker text that no file
of the copy may hold after the run (SC-001, SC-002); golden outputs unchanged by default (SC-003).

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | nothing is written into the Viber profile; `forget` changes only files viberdb wrote or the owner named |
| II. Privacy | the feature removes data on the owner's request; no text is printed by `forget` (counts only) |
| VI. Testability | each rule has a test on synthetic data on both layouts |

No violations.

## Design

- `Config`: `keep_own_deletions: bool` (true = all, the default), `forget_own_deletions_in: Vec<String>`.
- `backup::Options::own`: the policy; per account the chats of the list are resolved by id or name on the
  synced cache (a name that matches no chat is a warning, not an error).
- `history::build(.., own)`: `Judge` knows the chats whose own deletions go (all, or a set of chat ids
  of the profile); `Fate::Dropped` for a lost row or an own message deleted for everyone there, and for a
  message of the previous history whose old mark says it was the owner's; a profile row deleted for
  everyone that is the owner's keeps no old content. `Built::dropped`: the tokens dropped.
- `write_history`: file entries of dropped tokens leave the manifest; their files are removed after the
  commit; the new history is vacuumed when the policy is not the default.
- `forget`: a command of its own (US2), after US1.

## Steps (PRs)

1. Config keys, the merge rule, the backup (US1, FR-001-FR-003, FR-007).
2. `export` follows the rules (FR-006).
3. `viberdb forget` (US2, FR-004, FR-005).
4. Docs (FR-008) with each step; live check in the VM test chat.
