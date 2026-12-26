# Implementation Plan: Group members

**Branch**: `008-members` | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

A new reading command `members CHAT` lists the members of a chat from `ChatRelation` with their roles
(`PGRole`), their messages in the chat and the last one; `--all` adds former members, those a backup copy
noticed leaving (`ViberdbMembers`) and authors not in the list. `--history` reads the service messages of
membership (66, 67, 69, 77; `Body` holds MIDs) and, on a backup copy, the changes it noticed, without the
ones Viber keeps (FR-015). `chats --member CONTACT` lists the chats of a person with the role.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Testing**: the synthetic profile of `tests/backup.rs` (roles, MIDs, service messages, a member leaving
between two backups); a live run on a group of the work machine (113 members, 2 admins, 8 events with every
contact found by its MID).

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | it reads the cache or the copy |
| II. Privacy | phones of people outside the address book only with `--phones` |
| VI. Testability | synthetic data |

No violations.

## Design

- `viber::sql::member_roles`; `history::members`: roles, contacts by MID (`viber::merge::contacts`), the
  journal of a backup copy, the service messages of membership through the normalized message query.
- `cmd/members.rs`: rows, order, `--role`, `--all`, `--history`; `cmd/chats.rs`: `--member`.
