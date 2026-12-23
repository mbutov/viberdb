# Specification Quality Checklist: Group members

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - Assumptions list the Viber database tables and columns: this is a limit of the environment (what Viber keeps), not an implementation choice
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - the names of commands, parameters, fields and Viber tables are given on purpose: the interface for people and agents and the limits of what can be shown
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the FR-007 and FR-009 markers are removed: resolved on live profiles 2026-12-23 (Clarifications)
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded - User Story 4 stays: Viber keeps membership events (FR-009)
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [ ] No implementation details leak into specification - see the first item

## Notes

- Resolved: the numbers of members not in the address book - only with `--phones` (FR-003, the common rule 005 FR-019); authors outside the member list - `is_member: false` (FR-005).
- FR-007 and FR-009 are resolved on live profiles 2026-12-23: the role codes - by the list in the binary and the data (medium confidence), the membership events - service messages 66, 67, 69, 77; a member who left or was removed disappears from `ChatRelation`; `PGRole` in 29.x is the same.
- To check during implementation: adding, removing and leaving of a member in a test group (codes 67 and 65 - one case each); the meaning of `PGType` for communities and channels.
- Depends on 005 (choosing a contact by a number in any form, `--phones`) and 007 (message counting rules).
- Resolved: the backup notices group membership changes and keeps members who left (FR-013 - FR-015, 002 FR-029).
