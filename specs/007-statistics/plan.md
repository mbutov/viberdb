# Implementation Plan: Statistics

**Branch**: `007-stats` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

A new reading command `stats` reads the messages of the query once (the same `Data::messages` as
`messages`: edits folded, no reactions, FR-010) and counts them per key of one or two dimensions, or into
one summary. No text leaves it (FR-012).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new (`chrono` for ISO weeks).

**Testing**: the synthetic histories of 27.x and 29.x (FR-014), the sums against the summary and
`chats --all` (FR-011), rows with zeros (FR-008); a live run on the work machine (130 091 messages: the
rows by chat add up to `chats --all`).

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | it reads the cache |
| II. Privacy | no text, file name or link; phones by 005 FR-019 |
| VI. Testability | synthetic data on both layouts |

No violations.

## Design

- `cmd/stats.rs`: the key of a message per dimension (local time of the record: periods by its text, ISO
  week and weekday by `chrono`); `Count` per key in a `BTreeMap`; zeros for hours, days and periods of a
  single dimension; the order: periods, hours and days by time, others by `--sort`; `--limit` with a note.
- An MCP tool through `cmd::accepts`.
