# Specification Quality Checklist: Call log

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - Assumptions describe how Viber stores calls in 27.x and 29.x: this is a limit of the environment, not an implementation choice
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - the names of commands, options and record fields are given on purpose: this is the program interface for people and agents (constitution, principle V)
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the FR-006 marker is removed: decided by the test calls of 2026-12-23 (Clarifications)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria - FR-006 is checked by SC-001; codes not checked on data are not turned into words (FR-007)
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - see the first item

## Notes

- Decisions (Clarifications): `--with` for the other party, `--summary --by with|chat|month|year`, `--direction incoming|outgoing`, the `kind` field instead of `group`, a call update is an `edited` event with `edit_of`, numbers only with `--phones`, work with `--backup`, `--plain` and as an MCP tool by the common rule.
- FR-006 - decided by test calls and the history on 2026-12-23: the statuses of 27.x and 29.7 (Linux) are one scale, 6 - did not take place on this device, 9 - answered on another device (`answered_elsewhere`); 29.9.2 (Windows) writes 4 for all calls; the kind (audio or video) is not told apart on any version, `call_media` is null; unchecked codes are not turned into words (FR-007).
- Checked: calls only from the phone do not get into the computer database. Also to check: how the codes are written on macOS; whether Viber changes the call record after the call ends (User Story 4, scenario 3).
- FR-008 changes the output of `messages`, `watch`, `events`, `stats` on 27.x (calls appear).
- Depends on 005 (contact selection by a number in any record, `--phones`), 007 (calls in the message count) and 013 (the `edited` event for a call).
