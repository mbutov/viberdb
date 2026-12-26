# Implementation Plan: A chat filter for the backup copy, and removing what got into it

**Branch**: `021-backup-chat-filter` (each step a branch and a PR) | **Date**: 2026-12-26 | **Spec**: [spec.md](./spec.md)

## Summary

Chats get a third kind, `community` (`PGType = 3`), in every record that shows a kind. `[backup]` of the
config gets `kinds`, `include`, `exclude`; `backup` takes `--kinds`, `--include`, `--exclude` for one run.
Per account the filter is resolved on the synced cache into the set of chats it skips. The history of the
copy is built from a page copy of the cache as before, but the messages, reactions and other rows of the
skipped chats are taken out of it before the previous history is merged in: their messages in the copy are
carried over as they were and never marked deleted for the filter. Their files and icons are not planned.
A source of `--add` loses the chats that meet a skipped chat of the profile or that the filter does not take
by kind or name. The content fingerprint skips the skipped chats, and the manifest remembers the filter, so
the service writes nothing when only skipped chats changed and builds the history anew when the filter
changed. `forget` gets chat-level selection (`--excluded`, `--kind`), removes a chat whose messages all go,
`--from-sources`, `--origin` (recorded by `--add` from now on) and `--files-only`.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89. **Dependencies**: none new.

**Storage**: the config reader gets three keys (one-line arrays). The manifest gets two fields, written only
when not empty (`filter` per account; `dropped_files`, the keys of files `forget --files-only` removed), so a
copy without the feature stays byte-for-byte the same. `ViberdbOrigin` gets a column `Source` (added with
`ALTER TABLE` to histories that lack it; null for rows before the feature).

**Testing**: unit tests of the config and of the kinds; integration tests on the synthetic profile of
`tests/backup.rs` (a direct chat, a group, a community): the filter, a chat excluded later and included again,
`--add`, `--dry-run`, the service writing nothing, each new option of `forget` with a marker text no file may
hold after it; golden outputs unchanged without a filter, but the kind of a community.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | nothing is written into the Viber profile; the filter and `forget` change only the copy |
| II. Privacy | stderr names only what the owner wrote in the filter; `forget` prints counts, no text |
| VI. Testability | each rule has a test on synthetic data |

No violations.

## Design

- **Kinds** (`history/chats.rs`): `community` when `PGType = 3` (the column read when the table has it),
  before the group rule. `chats --kind` takes it (the MCP tool follows the clap enum). `business` is not
  offered (FR-001) until the hypothesis is checked.
- **Filter** (`backup::filter::ChatFilter`): `kinds: Option<Vec<String>>`, `include`, `exclude`; `takes(chat)`
  by the rule of FR-002; `describe()` - a stable text of the filter, empty for the default. A chat of the
  filter matches by id (the profile of this machine), by exact name (case and "ё" folded; every chat of that
  name) or by the whole phone of a direct chat; no partial names (a filter must not catch a chat by a part of
  its name). A spec that matches nothing, or a name that matches several chats, is a note once per run.
- **Building the history** (`history::build_forgetting(.., skip)`): before the merge, `strip` deletes from the
  page copy the events of the skipped chats and the rows that refer to them (every table with `EventID`, the
  likes of 27.x, the reactions and reminders by `ChatID`); the records of those chats stay for the merge, so
  that it matches them with the previous history. `Judge` gets no mark for a message of a skipped chat. After
  the merge, a skipped chat without messages leaves the history with its members; the member journal is not
  written for skipped chats.
- **Sources** (`history::add_source(.., skip, filter)`): the source chats that map to a skipped chat of the
  history, and those only the source has that the filter does not take by kind or name (ids belong to
  another machine), are left out of the merge. Their files: the files a run copied from sources for messages
  the new history does not have are removed again after the build. The history of an account only sources
  have is stripped of the chats the filter does not take.
- **Files**: `plan_message_files` and `plan_avatars_in` skip the messages and icons of skipped chats;
  `dropped_files` are never planned again.
- **No writes for skipped chats**: `content_fingerprint` with the skipped chats left out of the messages,
  chats and members it hashes; `AccountEntry::filter` must equal the current `describe()` for a history to
  count as current.
- **`backup --dry-run`**: per account the chats and messages taken and skipped, and the chats of the copy the
  filter skips now (evaluated on the history of the copy); nothing written.
- **`forget`**: `Filter` gets `kinds`, `excluded` (the filter of the config), `from_sources`, `origins`,
  `files_only`. Chat-level selection resolves chats of each history by kind or by the filter. After the
  messages go, every chat touched whose last message went, and every chat chosen by chat-level selection alone,
  leaves with its record, members, member journal and icon. `--files-only` removes the file entries and files
  of the chosen messages and adds their keys to `dropped_files`. A chat removed that the config filter still
  takes gets the warning of FR-013. The new options apply to the copy only: with `--export` they are refused.
- **Origin**: `ViberdbOrigin.Source` - the absolute path of the source as given to `--add`; carried with the
  rows; `info --backup` lists the sources of each account; `forget --origin PATH` matches it.

## Steps (PRs)

1. Kinds, the config, the filter in `backup`, `--add`, the service, `--dry-run` (US1-US3, FR-001-FR-008),
   with docs.
2. `forget`: chat-level selection, whole chats, `--from-sources`, the origin, `--files-only` (US4,
   FR-009-FR-014), with docs.
3. Live check on the laptop copy (counts only): `forget --kind community --dry-run` (SC-003).
