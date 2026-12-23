# Specification Quality Checklist: Backup comparison

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the questions are resolved, see Clarifications and Assumptions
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

- Decisions (Clarifications): one backup in a directory - the comparison sources are backup directories, backups of different dates are restored by the owner's backup system (FR-001); the general rule for deletions - a `deleted` record with the content from the old source and the mark (FR-002, FR-012; a mark in the old source is not a difference); `deleted_for: me` for gone messages, as in 002 and 013 (FR-005); the record kinds extend `watch`/`events`; `--summary` with `--by` and common field names (FR-008); key and machine id for each source (FR-013); `diff` is an exception to the general rule of reading commands (FR-014).
- Decisions in Assumptions: exit code, files are not compared, period of the new source.
- Depends on 001 and 002 (the 002 FR-023 mark); backups with added sources (004) are compared by the same rules.
- To check: SC-004 (5 s) is an estimate, on the owner's profile.
