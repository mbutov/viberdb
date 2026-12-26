# Implementation Plan: Address book export

**Branch**: `006-contacts` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

`contacts` gets the fields `client_name`, `birthday`, `in_address_book`, the choice `--chat` and
`--with-messages`, and `-o FILE`: the chosen contacts (the address book, or every contact with
`--all-known`) as vCard 3.0 cards or a CSV table, written into a new private file that replaces FILE.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: `base64` (already a dependency) for
photos, `sha2` for card ids.

**Storage**: the birthday and the avatar id come from a query of their own (`viber::sql::contact_extras`),
not from `CONTACTS`, which the content fingerprint of a backup hashes.

**Testing**: unit tests of escaping, folding and CSV fields; an integration test on the synthetic profile
with files (vCard with a photo, CSV, the refusals).

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | the file is written outside the profile only |
| II. Privacy | the file is private; phones of people outside the address book only with `--phones` |
| III. Data | names are cleaned of control characters and direction marks and escaped (FR-010) |

No violations.

## Design

- `cmd/contacts.rs`: the choice, the listing with the new fields, `-o` (refuses `-`), where photos are (the
  `Avatars` of the account, or the avatars of a backup copy by contact).
- `cmd/contacts_file.rs`: the format by `--as` or the extension; the checks (not in the profile, another
  kind of file only with `--force`); vCard 3.0 (`FN`, `N`, `NICKNAME`, `TEL`, `BDAY`, `CATEGORIES:Viber`,
  `PHOTO`, `UID` from the account and the phone), folded at 75 octets, CRLF; CSV with a BOM and `;`, a
  leading `=`, `+`, `-`, `@` of a text guarded; the summary.
- MCP: the writing options of `contacts` are not parameters of its tool.
