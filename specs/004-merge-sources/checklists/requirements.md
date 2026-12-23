# Specification Quality Checklist: Adding other sources to the backup

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [ ] Written for non-technical stakeholders - the identity rules (chat token, Viber member id) need knowledge of Viber data; without it the difference rules cannot be checked
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the questions are resolved, see Clarifications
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

- Depends on 001 and 002: adding sources is a `backup` mode (`backup DIR --add`), the result is a normal 002 backup.
- Decisions (Clarifications): one kind of backup, there is no `merge` command (FR-001, FR-012; removed FR-003, FR-013, FR-014, FR-017, FR-019 - FR-022); the general deletion rule (FR-009); messages only from added sources are not marked deleted on an update from the profile (FR-023); key and machine id for each source (FR-018).
- Resolved: message time when machine clocks differ (FR-010).
- Resolved: history in the latest available schema (002, FR-026); each account is merged into its own, accounts are not merged together (FR-004, 002 FR-027).
- Resolved: US2 (one number on several machines) - the owner's case, P2.
- Checked on live profiles 2026-12-23: the message token is the same on devices, for one-to-one chats the chat token is empty - a one-to-one chat is recognized by the other person (FR-006). To check on the owner's profile: SC-004 (2 min) - an estimate.
