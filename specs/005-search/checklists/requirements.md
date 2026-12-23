# Specification Quality Checklist: Search in chats and contacts

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - the names of commands, options and record fields are given on purpose: they are the interface of the program for people and agents (constitution, principle V)
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the questions are settled, see Clarifications
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Decisions (Clarifications): `--forms` and `--fuzzy`; phones of people outside the address book only with `--phones` (FR-019); the options of the context; the common convention of `--from`, `--by`, `--summary`, `--limit` and the names of the fields of summaries; the fields `forwarded`, `edit_of`, `match` (FR-020 - FR-022); messages deleted in Viber are found in a copy by text, `--deleted` (FR-023); the spec describes the new behaviour without notes on compatibility, changes go to `changes.md` of the minor version they come out in.
- The rules of comparing phones (the last 9 digits) and the syntax of regular expressions without backreferences are chosen in the Assumptions.
- The search of a chat by a member overlaps with spec 008: here a fuzzy search by name, there the exact list of common groups.
- The mark of a forward was found on live profiles 2026-12-23 (`Info.generalFwdInfo` and the flags, Assumptions; FR-020). To check: SC-002 and SC-003 on a 100 MB database.
- The plan (2026-12-23) added decisions of the agent for the owner to review (Clarifications, Session 2026-12-23).
