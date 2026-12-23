# Specification Quality Checklist: Attachment and link summaries

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [x] No implementation details (languages, frameworks, APIs)
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the questions are decided, see Clarifications
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded - the history and, with `--orphans`, download files without messages
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Decisions (Clarifications): download files without messages - only with `--orphans`; links from link messages and `http(s)://` addresses; the common convention `--from`, `--by`, `--summary` and the field names (`file_size`, `disk_size`, `url`, `title`, `domain`, `--found`); the `no_profile` status; `--copy-to` replaces nothing, so it does not need `--force`; work with `--backup`, `--plain` and as an MCP tool by the common rule.
- The names of `--copy-to` copies contain the sender name (FR-012); the export (003 FR-006) and the backup (002 FR-020) name the copies without it.
- Checked on live profiles 2026-12-23: Viber Desktop does not store voice message files on disk, a voice message is usually `missing` (Assumptions). Not checked on macOS.
- SC-003 (10 s for 20 000 attachments) depends on how many files have to be searched for by MD5; the number has to be checked on the owner's profile.
- SC-005 is checked by hand with an agent and the description in `llms.txt`.
