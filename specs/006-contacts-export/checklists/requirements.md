# Specification Quality Checklist: Address book export

**Purpose**: Validate specification completeness and quality before proceeding to planning
**Created**: 2026-12-22
**Feature**: [spec.md](../spec.md)

## Content Quality

- [ ] No implementation details (languages, frameworks, APIs) - Assumptions name the Viber database columns (`Contact.Name`, `ClientName` and others): this is the data source that sets the list of fields, not an implementation choice
- [x] Focused on user value and business needs
- [x] Written for non-technical stakeholders
- [x] All mandatory sections completed

## Requirement Completeness

- [x] No [NEEDS CLARIFICATION] markers remain - the questions are resolved, see Clarifications
- [x] Requirements are testable and unambiguous
- [x] Success criteria are measurable
- [x] Success criteria are technology-agnostic (no implementation details)
- [x] All acceptance scenarios are defined
- [x] Edge cases are identified
- [x] Scope is clearly bounded - fields that are not in the Viber database and the Google/Outlook CSV templates are out of scope
- [x] Dependencies and assumptions identified

## Feature Readiness

- [x] All functional requirements have clear acceptance criteria
- [x] User scenarios cover primary flows
- [x] Feature meets measurable outcomes defined in Success Criteria
- [x] No implementation details leak into specification

## Notes

- Decisions (Clarifications): by default only the address book, all known contacts - `--all-known`; the common `--force` rule (FR-008); the numbers of people not in the address book - only with `--phones` (FR-012); the field names `client_name`, `birthday`, `in_address_book`; there is no file output to stdout (FR-013 removed); the export works with `--backup`, photos from the backup avatars (FR-014).
- vCard version 3.0 is stated as a requirement of compatibility with import programs.
- Checked on live profiles 2026-12-23 (Linux and Windows): the contact photo is `Avatars/<DownloadID>`, the birthday `YYYY-MM-DD` is filled in for about 10% of contacts (Assumptions). To check: the same on macOS; the meaning of the address book flag.
- Which programs update cards by identifier on repeated import instead of creating duplicates is not checked; so SC-002 checks only that the file and the identifiers stay the same.
