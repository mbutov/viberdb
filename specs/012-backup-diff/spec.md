# Feature Specification: Backup comparison

**Feature Branch**: `012-backup-diff`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-27)

**Input**: User description: "What appeared, what changed (edits) and what was deleted between two backups or between a backup and the live history."

## Clarifications

### Session 2026-12-22

- Q: How to treat messages deleted in Viber in the export (003), the backup (002), when adding sources (`backup --add`, 004) and in the comparison? -> A: one rule: a message deleted in Viber keeps its previous content and gets the mark "deleted in Viber" with the time when the deletion was noticed (owner decision 2026-12-22); in the comparison the `deleted` record carries the content from the old source and this mark (FR-002, FR-012).
- Q: How does the `deleted` record of the comparison differ from the `deleted` event of `watch` and `events`? -> A: here it is the full message record with the content from the old source; a message that is simply absent in the new source is `deleted_for: me` ("gone from the profile", as in 002 and 013). The record kinds extend `watch` and `events`, they do not match them (agreed 2026-12-22; FR-002, FR-005).
- Q: How does the summary work? -> A: `--summary` is a simple switch together with `--by chat|month` (default `chat`); the fields are the common summary names `messages`, `first`, `last` (005, 007, 010) and the counts `edited`, `deleted`, `deleted_everyone`, `deleted_me` (agreed 2026-12-22; FR-008).
- Q: How to set the key or the machine id for a profile source? -> A: `--machine-id`, `--key` and `--account` apply to each profile source; a source with a different machine id is given as a copy of the profile with a `machine-id` file inside, as in 004 (agreed 2026-12-22; FR-013).
- Q: How is the account chosen if the backup directory has several accounts? -> A: `--account` for all sources; without it - the default account of each source; if they differ - exit code 1 (agreed 2026-12-23; FR-016).
- Q: Does `diff` work with `--backup`, `--plain` and as an MCP tool? -> A: no, this is an exception to the general rule of reading commands (the rule is an owner decision 2026-12-22; the exception is agreed): the comparison sources are arguments, and the MCP server takes sources only from the launch parameters (011 FR-002) (FR-014).
- Q: A series of snapshots or one backup? -> A: one constantly updated backup in a directory (002); a comparison source is a backup directory (its only backup), a decrypted backup or a profile; two backups of different dates are the same `DIR` restored by the owner's backup system for two dates, or two different backup directories; `diff DIR` compares the backup with the live history; there is no more choice of "the newest snapshot" (owner decision 2026-12-22; FR-001, FR-012).
- Q: What to call a message that simply disappeared from the new source? -> A: `deleted_for: me`, as in the backup (002) and `watch`/`events` (013): "gone from the profile - deleted for me, chat cleared or history not loaded"; there is no separate `missing` (owner decision 2026-12-23; FR-002, FR-005).

### Session 2026-12-23

- Q: Should `diff` show messages removed by the Viber community cleanup? -> A: no (owner decision 2026-12-23; FR-017, 002 FR-033).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - What was deleted and edited since the last backup update (Priority: P1)

The owner notices that something disappeared or was edited in a chat and runs `viberdb diff DIR`: viberdb compares the backup in the directory `DIR` (002) with the live history and shows messages that are new, edited and deleted since the last backup update; for edited and deleted ones it shows the previous content from the backup.

**Why this priority**: The live Viber will not show the previous text, but the backup keeps it; this is the main value of the comparison.

**Independent Test**: Make a backup (002), then in a synthetic live database add a message, edit one, delete one for everyone and one for me; `viberdb --format json diff DIR` gives exactly four records of the right kinds.

**Acceptance Scenarios**:

1. **Given** a backup and a live history where one message was edited after the backup update, **When** the owner runs `viberdb diff DIR`, **Then** viberdb prints an `edited` record with the new text and the previous one in `old_text`.
2. **Given** a message deleted for everyone after the backup update, **When** the owner runs `viberdb diff DIR`, **Then** viberdb prints a `deleted` record with `deleted_for: everyone` and the message content from the backup.
3. **Given** a message that is not in the live history after the backup update (for example, deleted for me), **When** the owner runs `viberdb diff DIR`, **Then** viberdb prints a `deleted` record with `deleted_for: me` and the content from the backup.
4. **Given** new messages after the backup update, **When** the owner runs `viberdb diff DIR`, **Then** each one is printed as a `message` record, and an edit event is not printed as a separate record.

---

### User Story 2 - Between two backups (Priority: P2)

The owner compares two backups of different dates (for example, one from a month ago and one from yesterday): the same directory `DIR` restored by his backup system for two dates, or two different backup directories: `viberdb diff OLD NEW`.

**Why this priority**: It is needed to study the past when the live history has already moved on; it is used less often than P1.

**Independent Test**: Two synthetic backup directories with known differences; the comparison gives exactly these differences; a backup compared with itself gives empty output.

**Acceptance Scenarios**:

1. **Given** two backups of one account, **When** the owner runs `viberdb diff OLD NEW`, **Then** viberdb prints the differences from old to new in the order of message time.
2. **Given** a backup, **When** the owner compares it with itself, **Then** the output is empty, exit code 0.
3. **Given** backups of different accounts, **When** the owner runs `diff`, **Then** viberdb exits with code 1 and names the accounts.
4. **Given** the second backup was made after a reinstall into another directory and its history starts later, **When** the owner runs `diff`, **Then** messages older than the start of the second history are not printed as deleted, and their count is reported in one line in stderr.

---

### User Story 3 - Summary by chats (Priority: P3)

The owner (or cron after the backup) looks not at the messages themselves but at how many appeared, were edited and were deleted in each chat: `viberdb diff DIR --summary`.

**Why this priority**: A quick overview and a cron report without message text; the records themselves give the same in detail.

**Independent Test**: On the same data as for P1, `--summary` gives the counts 1, 1, 1, 1 for the chat and a total.

**Acceptance Scenarios**:

1. **Given** differences in several chats, **When** the owner runs `viberdb diff DIR --summary`, **Then** viberdb prints one line per chat with differences (number, name, counts of new, edited, deleted for everyone and gone from the profile (`me`)) and a total, without message text.

---

### Edge Cases

- A message appeared and was edited between backups: one `message` record with the new text and `edited`.
- A message was edited, then deleted for everyone: one `deleted` record with the content from the old backup.
- A message was edited several times: one `edited` record, `old_text` is the text from the old backup.
- A message was deleted for everyone or marked "deleted in Viber" already in the old source, and in the new one it is deleted, marked or gone: not printed (for example, `diff DIR` after cron updated the backup: the deletion is already visible in the backup with the mark, `viberdb --backup DIR messages`).
- A message in the new backup is marked "deleted in Viber" (002, FR-022), in the old one it is not: a `deleted` record with the content and `deleted_for` from the mark; if the mark was already in the old backup - not printed.
- A message appeared and was deleted for everyone between backups: a `deleted` record with what is known from the new backup.
- Only something that is not content changed (the file path after download, read state, reaction counters): not printed.
- A chat is not in the new backup: its messages that fall into the period of the new history are printed as `deleted` with `deleted_for: me`.
- A message without `token`: it is identified the same way as when adding sources (`backup --add`, 004): chat, time, direction, author, type, text.
- The old backup is newer than the new one by state time (arguments swapped): a warning in stderr, the comparison runs in the given order.
- Backups of different Viber versions (27.x and 29.x) or a backup with added sources (004): compared by the same rules.
- Chat numbers differ between backups (a backup with added sources against a live profile): `chat_id` and `chat` are taken from the new backup, for chats that are not in it - from the old one.
- The live history changes during the comparison: a consistent state is used (001).
- The backup is updated (`backup`) during the comparison: a whole backup is read, before or after the history and the manifest are replaced (002, FR-009).
- The backup directory is restored to the moment of an interrupted update (extra files, 002 FR-009): the previous whole backup is compared, the extra files do not get in the way.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `diff OLD [NEW]` MUST compare the history of one account in two sources and print the differences from `OLD` to `NEW`; a source is a backup directory (002, including one with added sources 004), a decrypted SQLite backup or a profile; without `NEW` - the live history of the profile (`--profile`, `--account`). Backups of different dates are the same directory restored by the owner's backup system for two dates, or two different backup directories; viberdb does not look for them itself.
- **FR-002**: A difference MUST be printed as a message record (fields as in `messages`) with the field `event`: `message` - the message is only in the new source; `edited` - the content changed, the record carries the new content and the previous text in `old_text`; `deleted` - the full message record with the content from the old source and the mark "deleted in Viber" (002, FR-023): `deleted_for` is `everyone` (deleted for everyone in the new source) or `me` (gone from the profile: the message is not in the new source, or the new source is a backup that marked it `deleted_for: me`; this means "deleted for me, chat cleared or history not loaded"), and `deleted_in_viber` is the time from the backup mark, otherwise the state time of the new source.
- **FR-003**: Messages MUST be matched by `token`, without `token` - by chat, time, direction, author, type and text; an edit event MUST NOT be printed as a separate message.
- **FR-004**: Content MUST mean text, type, name, size and MD5 of the file; a change of file paths, read state and reaction counters MUST NOT give a difference.
- **FR-005**: A message of the old source that is not in the new one MUST be printed as `deleted` with `deleted_for: me` only if its time is not earlier than the oldest message of the new source; other such messages MUST NOT be printed, and their count MUST be reported in one line in stderr.
- **FR-006**: `--chat CHAT`, `--since`, `--until` MUST limit the comparison by chat and message time the same way as in `messages`; with `--reactions` added reactions (`reaction`) and removed ones (`deleted` with type `reaction`) MUST be printed.
- **FR-007**: Records MUST go in the order of message time, in the formats text, TSV and JSON Lines; in the human-readable text an edit shows the previous and the new text.
- **FR-008**: `--summary` MUST print, instead of records, one line per value of `--by chat|month` (default `chat`) with differences: for a chat `chat_id` and `chat`, for a month `period`; the counts `messages` (new), `edited`, `deleted` (total), `deleted_everyone`, `deleted_me`, the time `first` and `last` of the differences (common summary names, 005 FR-012); and a total line, without message text.
- **FR-009**: The exit code MUST be 0 if the comparison was done (with or without differences), and 1 on error; sources of different accounts are an error.
- **FR-010**: `diff` MUST open the sources read-only and MUST NOT write anything to disk except the viberdb cache for the live history.
- **FR-011**: If the state time of the old source is newer than that of the new one, viberdb MUST warn in stderr and compare in the given order.
- **FR-012**: The mark "deleted in Viber" in a backup (002, FR-023) MUST count as a deletion: if it appeared in the new source - a `deleted` record with `deleted_for` and `deleted_in_viber` from the mark; if it was already in the old one - no difference, including when in the new source the message is deleted for everyone or absent.
- **FR-013**: The global `--machine-id`, `--key` and `--account` MUST apply to each profile source (and to the live profile without `NEW`); a source that needs a different machine id MUST be given as a copy of the profile with a `machine-id` file inside (as in 004, FR-018).
- **FR-014**: `diff` is an exception to the general rule of reading commands: with `--backup` or `--plain` it MUST exit with code 1 and an explanation (the sources are arguments) and MUST NOT be an MCP tool (011, FR-002).
- **FR-015**: A backup message that the backup got only from an added source and never saw in the profile (004, FR-023) MUST NOT be printed as deleted when the backup is compared with the live history if it is not in the profile: this way `diff DIR` agrees with the marks of the backup itself.
- **FR-016**: The comparison account MUST be chosen by `--account` for all sources, including backup directories with several accounts (002 FR-027); without `--account` each source uses its default account (for a profile and a backup - the one marked as default, for a decrypted backup - its only one); if these accounts differ, viberdb MUST exit with code 1 and name the accounts of the sources.
- **FR-017**: A community message that is not in the new source MUST NOT be printed as `deleted` if it is older than the oldest event left in this community in the new source (not counting pinned ones) - this is the Viber cleanup (002, FR-033); such messages are counted in the same stderr line as the messages outside the period (FR-005).

### Key Entities

- **Comparison source**: a backup directory (002), a decrypted backup or the live history of one account; each has a state time and an oldest message.
- **Difference**: a message record of kind `message`, `edited` or `deleted` (`deleted_for`: `everyone`, `me`; `deleted_in_viber`), for an edit - with the previous text.
- **Period of the new source**: from its oldest message to the state time; things gone outside the period do not count as deletion.
- **Difference summary**: counters of difference kinds by chats and a total.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On synthetic pairs with known differences (new, edited, deleted for everyone, gone, without `token`, edit events) `diff` gives exactly these differences, with nothing extra, for Viber 27.x and 29.x.
- **SC-002**: Comparing a backup with itself gives 0 records.
- **SC-003**: If the new history starts later than the old one (reinstall), no message older than its start is printed as deleted.
- **SC-004**: `viberdb diff DIR` for a 100 MB database with an up-to-date cache finishes within 5 s in 95% of runs on the owner's work machine.
- **SC-005**: A `message` record matches the record of the same message in `messages` of the new source, except the field `event`.

## Assumptions

- Features 001 (own decryption) and 002 (backup, backup directory) are ready; backups with added sources (004) are compared the same way.
- Backups by date are kept by the owner's backup system on top of `DIR` (002); the owner restores the needed date and passes the path.
- The record kinds extend `watch` and `events` (013): the same `message`, `edited`, `deleted` and `deleted_for`, but without `cursor`; `deleted` here is the full record with the content from the old source (in `watch` and `events` - only time, chat, `token` and `deleted_for`), the new fields are `old_text` and `deleted_in_viber` (from the 002 mark).
- Showing the previous content of edited and deleted messages is the goal of the feature: this is the owner's own backup, the output goes only to stdout.
- "Gone from the new source" does not always mean "deleted by the owner for himself" (the chat could be cleared, the history could fail to load after a reinstall); `deleted_for: me` in all commands means exactly "gone from the profile", the documentation explains this.
- The exit code does not follow the `diff(1)` custom (1 on differences): the constitution (V) reserves 1 for errors; for cron there is `--summary`.
- Message files are not compared: a new message with a file is visible as a `message` record, and the 002 backup keeps files copied once (002, FR-006); files missing on the machine are shown by `attachments --missing`.
- Chat renames and contact name changes are not printed; names are taken from the new source.
- Viber 29.x cleans up communities at each start (found in the 29.7 binary and seen on the laptop data 2026-12-23): in each community only the last 100 events are kept (except pins and messages not yet sent), older ones are deleted, then contacts not from the address book that have no events left are deleted. Such losses do not count as deletion (FR-017, 002 FR-033).
