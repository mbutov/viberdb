# Implementation Plan: Call log

**Branch**: `009-calls` | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

## Summary

Calls are already records of type `call` on 27.x and 29.x (spec 016 T015: a call of 27.x is read as a
message of code CALL with `call_type` and `call_status` in its Info). The reading query gets a 15th column,
the duration (`Events.Duration` of 29.x, `Calls.Duration` of 27.x, null for other rows), and a `call` record
gets `call_media` (null: no code tells audio from video), `call_outcome` (FR-006), `call_type`,
`call_status`, `duration`. A new reading command `calls` lists them with the other party, filters, the time of
a call back, and `--summary --by with|chat|month|year`; it is an MCP tool like the other reading commands.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Storage**: none; the content fingerprint of a backup (spec 002, #191) keeps its 14 columns, so copies are
not built anew by the new column.

**Testing**: unit tests of the outcome rule; golden outputs of the synthetic schemas (the call of the
fixtures, message 17) gain the call fields; integration tests of `calls` on 27.x and 29.x with the same calls
(SC-002); the MCP list of tools.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | `calls` reads the cache, as `messages` |
| II. Privacy | the phone of a person outside the address book only with `--phones` (005 FR-019) |
| V. Stable output | new fields only on `call` records, in a fixed order; existing fields unchanged |
| VI. Testability | synthetic 27.x and 29.x databases with the same calls |

No violations.

## Design

- `viber::sql::messages`: `duration` after `cflag`; `Layout::event_duration`, `calls_duration`;
  `content` selects the 14 columns it hashed before.
- `history::record::Call` (`media`, `outcome`, `call_type`, `call_status`, `duration`), `Message::call`; the
  outcome by FR-006: status 9 `answered_elsewhere`, 6 `not_connected`, else `connected` when the duration is
  more than 0, else `not_connected`. The fields follow `forwarded` in the record.
- `cmd/calls.rs`: every call of the history read once (oldest first) with its other party (the other member
  of a direct chat; the caller of an incoming group call), `called_back` (the first outgoing call to the same
  contact after an incoming `not_connected` one), then the filters, the order, `--limit`; `--summary` sums by
  the dimension. `--media` gives nothing and says why on stderr.
- `cmd::accepts("calls")`: every source, an MCP tool.

## Steps (PRs)

1. The duration and the call fields of records, `calls`, docs (US1-US4, FR-001-FR-010).
2. Live check on profiles (SC-001): the test chat of the VM and the laptop, counts and fields only.
