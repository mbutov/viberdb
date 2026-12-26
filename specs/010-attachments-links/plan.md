# Implementation Plan: Attachment and link summaries

**Branch**: `010-attachments` (each step a branch and a PR) | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

## Summary

`attachments` takes an optional chat (every chat, newest first), the filters `--type`, `--from`, `--found`,
`--missing`, `--deleted`, `--orphans`, totals with `--summary --by type|chat|from|month`, and works with
`--plain` (status `no_profile`); records keep their fields and add `chat_id`, `chat`, `file_size`,
`disk_size`, `forwarded`. `--copy-to` without a chat writes a directory per chat, private files, and refuses
a directory inside the profile. A new reading command `links` lists the addresses of link messages and of
`http(s)://` in texts, with filters and totals by domain, chat, sender or month; it never opens them.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Testing**: the synthetic profile with files of `tests/backup.rs` (found, thumbnail, missing, a stray
download), a plain copy, goldens; `links` on the synthetic histories of 27.x and 29.x.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | `--copy-to` writes only into the directory given, never inside the profile; `links` uses no network (FR-010) |
| II. Privacy | copies are private to the user; phones follow 005 FR-019 |
| V. Stable output | the fields of `attachments` keep their order, new ones follow |
| VI. Testability | each filter and total has a test on synthetic data |

No violations.

## Design

- `cmd/attachments.rs`: `State` (`file`, `thumbnail`, `missing`, `no_profile`, `orphan`); the query takes the
  chat, the period, `--from` (`resolve_author`), the types (`TypeSet`), `--deleted`, newest first without a
  chat; `Groups`/`Total` for `--summary` (disk bytes by path, each file once, FR-006); `--orphans` resolves
  every message with a file and lists `Attachments::downloads` the history does not refer to.
- `cmd/links.rs`: URLs from link messages (the URL of the preview) and `http(s)://` in texts and captions;
  `domain` without `www.`; `--domain` matches the domain and its subdomains; `--summary --by
  domain|chat|from|month`.

## Steps (PRs)

1. `attachments` (US1-US3 of attachments, FR-001-FR-006, FR-011-FR-013).
2. `links` (FR-007-FR-011).
