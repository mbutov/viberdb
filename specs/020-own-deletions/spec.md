# Feature Specification: What the owner deleted

**Feature Branch**: `020-own-deletions`

**Created**: 2026-12-24

**Status**: Implemented (2026-12-25)

**Input**: User description (issue #180): "The user sometimes wants to delete events himself and does not want them to get into the cache or the backup."

## Clarifications

### Session 2026-12-24 (the owner)

- Q: The default of the backup copy for what the owner deleted? -> A: Keep it, as now (`keep_own_deletions = "all"`); not keeping is the owner's choice in the config.
- Q: One setting, or per chat as well? -> A: Per chat as well.
- Q: Does `forget` touch export directories? -> A: Yes, the export directories the owner names.

## Research

- Who deleted a message can be told from the database:
  - a row gone from the database ("delete for me", a cleared chat, disappearing messages, the same done on another device of the owner) - the owner;
  - the owner's own message turned into "deleted for everyone" - the owner;
  - a message of someone else turned into "deleted for everyone" - its sender or an admin of the group.
- The cache (spec 001) follows the database: a row gone from Viber is gone from the cache at the next sync; the deletion journal (spec 013) keeps the time, the chat, the token and the event id, no text. Freed space of a page keeps old bytes in the cache exactly as in Viber's own file.
- The backup copy (spec 002) keeps every deleted message with the mark; its older histories (`history-N.db` after a change of the schema) keep what they had; the copied files of messages stay in `files/`.
- An export (spec 003) keeps a message lost by the source marked, in `messages.jsonl` and the pages.
- The continuous backup (spec 018) updates the copy within a minute: a message the owner deletes later than that is in the copy.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - What I delete does not stay in the copy (Priority: P1)

The owner sets `keep_own_deletions = "none"` (or lists chats); a message they delete in Viber leaves the copy at the next update, while messages others deleted stay marked.

**Why this priority**: the owner's deletion is a decision about their data; the copy must not overrule it when told so.

**Independent Test**: a synthetic profile; the owner deletes an incoming message for themselves, their own message for everyone, and the other side deletes a message for everyone; with `none` the copy has only the last one (marked), with `all` all three.

**Acceptance Scenarios**:

1. **Given** `keep_own_deletions = "none"`, **When** the owner deleted a message for themselves and `backup` runs, **Then** the copy no longer has it, nor its row in the journal of the copy, nor its copied file.
2. **Given** `none`, **When** the owner deleted their own message for everyone, **Then** the copy drops its old text too.
3. **Given** `none`, **When** someone else deleted their message for everyone, **Then** the copy keeps it marked, as now.
4. **Given** `all` (the default), **When** `backup` runs, **Then** the copy keeps everything as now.
5. **Given** the chats listed in `[backup] forget_own_deletions_in`, **When** `backup` runs, **Then** only in those chats the owner's deletions leave the copy.

---

### User Story 2 - Forget what is already kept (Priority: P1)

The owner removes chosen messages from everything viberdb keeps: `viberdb forget` with a chat, a period, a message, or "everything I deleted".

**Independent Test**: a copy with older histories, copied files, a cache with a journal and an export directory; after `forget` the chosen messages are in none of them, and the bytes of their texts are found in none of the files (a search for a unique marker text).

**Acceptance Scenarios**:

1. **Given** a copy, **When** the owner runs `viberdb forget DIR --chat X --since D`, **Then** those messages leave the current and the older histories of the copy, their files leave `files/`, the manifest counts change, and no file of the copy has their text.
2. **Given** `--deleted-by-me`, **When** `forget` runs, **Then** exactly the messages the owner deleted (by the rules of the research) leave the copy.
3. **Given** export directories named with `--export DIR`, **When** `forget` runs, **Then** the messages leave `messages.jsonl` and the pages of those exports, and their copied files.
4. **Given** the cache, **When** `forget` runs, **Then** the journal of deletions loses the records of those messages.
5. **Given** a copy of several accounts, **When** `--chat` names a chat that more than one of them has (a chat id is a number of its own in each), **Then** `forget` removes nothing and lists the accounts; `--account PHONE` limits it to one.
6. **Given** `--dry-run`, **When** `forget` runs, **Then** it reports what it would remove (counts per chat and place) and changes nothing.

### Edge Cases

- A message still in Viber cannot be forgotten from the cache (the cache follows Viber): `forget` says so and forgets it from the copy and the exports only; the next `backup` would bring it back unless it is deleted in Viber too - the report says that.
- `forget` while `backup --follow` runs: it waits for the lock of the copy.
- A reaction of the owner taken back is not a deletion of a message; reactions of a forgotten message go with it.
- A cleared chat (all its messages gone at once) counts as the owner's deletion.
- With `none`, a message restored in Viber (a backup of Viber restored) comes back into the copy as new.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The merge of a backup history MUST tell the owner's deletions (a lost row; the owner's own message deleted for everyone) from the deletions of others (someone else's message deleted for everyone).
- **FR-002**: `[backup] keep_own_deletions` in `config.toml` MUST accept `all` (default: everything stays marked, as now) and `none` (the owner's deletions leave the copy at the next update); `[backup] forget_own_deletions_in` MUST list chats (ids or names) where the owner's deletions leave the copy whatever `keep_own_deletions` says.
- **FR-003**: A message that leaves the copy by FR-002 MUST leave with its rows in the tables of viberdb (marks, origin), its reactions and its copied files, and its text MUST NOT stay in the file (`secure_delete` and VACUUM of the history after such a change).
- **FR-004**: `viberdb forget DIR` MUST remove the chosen messages (`--chat`, `--since`, `--until`, `--message TOKEN`, `--deleted-by-me`; at least one) from the current and the older histories of the copy, its files and manifest, the deletion journal of the cache, and the export directories given with `--export`; it MUST report the counts per place; `--dry-run` MUST change nothing.
- **FR-005**: `forget` MUST leave no bytes of the removed texts in the files it changed (`secure_delete`, VACUUM; an export rewritten through a new file). The quotes of the removed messages in replies and pins lose their text too. A database of an unknown schema kept aside cannot be rewritten: `forget` MUST name it and end with exit code 1.
- **FR-006**: `export` MUST follow `keep_own_deletions` and `forget_own_deletions_in` as the backup copy does.
- **FR-007**: The continuous backup (spec 018) MUST apply the same rules at every update.
- **FR-008**: The documentation (en, ru) and `llms.txt` MUST describe the rules, `forget`, and that an agent runs `forget` only when the owner asks.

### Key Entities

- **Own deletion**: a message the owner deleted, by the rules of the research.
- **Forget request**: what to remove (filters) and where (the copy, the cache journal, exports).

## Success Criteria *(mandatory)*

- **SC-001**: With `none`, no file of the copy contains the text of a message the owner deleted, after the next `backup` (a search for a marker text in the test).
- **SC-002**: After `forget`, no file of the copy, the cache journal or the given exports contains the forgotten texts.
- **SC-003**: With the default, the copy is byte-for-byte what it would be without this feature (golden outputs unchanged).

## Assumptions

- The rules use what the database says; a deletion done by Viber itself for the owner (disappearing messages, a cleared chat) counts as the owner's.
- The constitution (II) holds: `forget` removes data only from files viberdb wrote or the owner named; it never touches the Viber profile.
