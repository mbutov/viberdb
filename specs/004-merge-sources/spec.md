# Feature Specification: Adding other sources to the backup

**Feature Branch**: `004-merge-sources`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-25)

**Input**: User description: "One history from several sources (an old backup and the current profile after a reinstall, backups from several machines) without repeats: messages have a global `token`; how repeats and differences such as an edited or deleted message are resolved, and how commands work with the merged history."

## Clarifications

### Session 2026-12-22

- Q: Where to store the history from several sources? -> A: in a normal 002 backup: `backup DIR --add SOURCE...` merges the sources into the backup in `DIR` once; there is no separate `merge` command and no separate kind of directory, after that the normal `backup DIR` from cron updates the backup (owner decision 2026-12-22, replaces the earlier "a separate backup in its own directory"; FR-001, FR-002, FR-012).
- Q: What to do with a message that is deleted in one source but has content in another? -> A: the general deletion rule for the export (003), the backup (002), adding sources (`backup --add`) and the comparison (012): the content from any source is kept with the mark "deleted in Viber" and the time when the deletion was noticed (owner decision 2026-12-22; FR-009).
- Q: How to give a key or a machine id for several sources? -> A: `--machine-id`, `--key` and `--account` apply to each profile source; a source with a different machine id is given as a profile copy with a `machine-id` file inside (agreed 2026-12-22; FR-018).
- Q: Which commands work with a backup with added sources? -> A: it is a normal 002 backup: all 002 rules for `--backup`, `decrypt`, `watch`, `events`, `backup --check` apply without changes (FR-012).
- Q: A message came from an added source, but it is not in the profile: is it deleted? -> A: no: on an update from the profile, the mark "deleted in Viber" goes only to a message that the backup saw in the profile (002, FR-024 and FR-023 here).
- Q: Sources of different schema versions (27.x and 29.x)? -> A: the history is stored in the latest available schema; a source of an older schema is migrated when it is merged (owner decision 2026-12-22; 002 FR-026).
- Q: A source with a different account or with several accounts? -> A: each account of the source is merged only into the history of the same account in the backup; an account that is not in the backup is added as a separate history; histories of different accounts are not merged (owner decision 2026-12-22; FR-004, 002 FR-027).
- Q: Is the case "one number on several machines" (US2) needed? -> A: yes, it is the owner's case: one number on the work machine and the laptop, another one on the Mac mini and in a VM (owner clarification 2026-12-23).
- Q: Are the avatars and the group membership log of a source merged? -> A: yes: avatars - from any source that has them, by the rules for message files (002 FR-028); the group membership log of a source backup (002 FR-029, 008 FR-013) - with its events kept, without repeats by member, chat, action and time (owner decision 2026-12-23; FR-025).
- Q: The time of one message differs between sources (machine clocks)? -> A: the time with which the message first got into the backup stays; a difference of more than a minute gives a warning in stderr with the `token` (owner decision 2026-12-22; FR-010).

### Session 2026-12-23

- Q: Are chat and message tokens the same on different devices? -> A: the message `token` is the same on the devices of one number and for the sender and the receiver (on the work machine and the laptop almost all common messages matched); for one-to-one chats the chat token is empty on all machines, so a one-to-one chat is recognized only by the phone number of the other person (or by the Viber member id), a group and a community - by the chat token, which matches across devices (checked on live profiles 2026-12-23; FR-005, FR-006).
- Q: How are the reactions of a source merged? -> A: the reactions of a message are taken from the profile if the backup saw this message in the profile; otherwise - from the source; a removed reaction is not restored (owner decision 2026-12-23; FR-026, 002 FR-032).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Old backup and current profile (Priority: P1)

After a system reinstall the owner has the old history in another place (the directory of an earlier 002 backup or a decrypted copy from `decrypt -o`) and a new Viber profile that has none or only part of the old messages. He runs `viberdb backup DIR --add OLD_BACKUP` and then works with one history: `viberdb --backup DIR messages <chat>` shows old and new messages in a row, each one once; cron keeps updating `DIR` with the normal `backup DIR`.

**Why this priority**: This directly follows from the owner's loss: the history is split by the reinstall, but the search must cover all of it.

**Independent Test**: Take a synthetic old backup and a profile of one account with a common period (some messages in both, some only in one, one edited, one deleted for everyone), run `backup DIR --add`, then `backup DIR` twice; check the number of messages, no repeats by `token`, the difference rules and no false deletion marks.

**Acceptance Scenarios**:

1. **Given** an old backup and the current profile with a common period, **When** the owner runs `viberdb backup DIR --add OLD_BACKUP`, **Then** `DIR` has a backup where each message (by `token`) occurs once.
2. **Given** the same chat in both sources under different numbers, **When** the owner runs `viberdb --backup DIR chats`, **Then** the chat is shown once, and its message count has no repeats.
3. **Given** a message that was edited after the old backup, **When** the owner views the chat, **Then** he sees the new text and `edited`.
4. **Given** a message from the old backup that is not in the current profile, **When** cron then runs `viberdb backup DIR`, **Then** the message stays in the backup without the mark "deleted in Viber".
5. **Given** a message deleted for everyone in the current profile, but with text in the old backup, **When** the owner views the chat, **Then** he sees the old text with the mark "deleted in Viber".
6. **Given** the same source added a second time, **When** the owner runs `backup DIR --add` with it, **Then** the backup history does not change.

---

### User Story 2 - Backups from several machines (Priority: P2)

The owner uses one Viber account on several machines; each has its own part of the history and its own downloaded files. He adds to the backup the profile copies or the backup directories (002) of the other machines and gets the history and files from all machines.

**Why this priority**: This is the owner's case: one of his numbers is connected on the work machine (Viber 27.x) and on the laptop (29.x), another one on the Mac mini and in a Windows VM; each machine has its own downloaded files and its own history depth. Still, the main case is P1: without it the history is split by the reinstall.

**Independent Test**: Two synthetic profile copies of one account with `machine-id` files inside, each with different downloaded files; after `backup DIR --add` of the second one, `viberdb --backup DIR attachments <chat>` finds files from both. On live data: a backup on the owner's work machine, with the profile of his laptop added to it (the same number, schema 83); the check uses only counters and hashes, without printing the content.

**Acceptance Scenarios**:

1. **Given** a source that has other message files downloaded, **When** the owner adds it to the backup, **Then** the backup contains files from the profile and from the source.
2. **Given** the same file (the same size and MD5) in the profile and in the source, **When** the owner adds the source, **Then** the backup has it once.
3. **Given** a profile copy from another machine without a `machine-id` file and without a matching key, **When** the owner adds it, **Then** viberdb exits with exit code 1, names this source, and the backup does not change.

---

### Edge Cases

- A message has no `token` (0 or empty, for example service events): it is recognized by chat, time, direction, author, type and text.
- One `token` in two sources belongs to different chats or authors (data corruption): the version from the source with the newer state is taken, a warning with the token (without text) in stderr, exit code 0.
- The time of one message differs between sources (machine clocks): the time with which the message first got into the backup is kept and does not change later; on a difference of more than a minute - a warning in stderr with the `token` (without text), exit code 0 (FR-010).
- An edit event (`Info.edit`) does not become a separate message if the original message is in the backup.
- Sources of different Viber versions (27.x and 29.x): the history of a source of an older schema is migrated to the backup schema when it is merged; a source of a newer schema than the backup migrates the whole history of the account in the backup to its schema (002, FR-025, FR-026).
- The source has several accounts or a different account than the profile: each account is merged into its own history, a new account is added separately (FR-004).
- A chat is renamed or a member changed the name: the name is taken from the source with the newest state.
- The owner left a group or deleted a chat in the profile: the chat and its messages stay (marks - by 002, FR-022 and FR-024).
- Reactions: for a message that the backup saw in the profile, the reactions are as in the profile (002, FR-032), the reactions of the source are not added; for a message only from the source, the reactions are taken from the source (FR-026).
- The source is a 002 backup where a message is marked "deleted in Viber" (002, FR-022): the content and the mark are kept, even if in another source the message has no mark.
- A source is given twice or was already added: the result does not change.
- A source cannot be read (the key did not fit, the file is damaged): exit code 1, the backup does not change; there is no partial adding without a warning.
- The source is a decrypted copy without files (`decrypt -o`): the messages are taken, the files are searched for in the profile and the other sources.
- A message file in two sources with one name but different content: the backup has both, the message gets the one whose size and MD5 match the message.
- There is no Viber on the machine (old backups are collected on a new machine before Viber is installed): `backup DIR --add` adds only the named sources, with a warning in stderr that there is no profile.
- The run is interrupted: the previous backup is intact, `DIR` can have extra files left, the next run reuses them or `backup --check --repair` removes them (002, FR-009).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `backup DIR --add SOURCE...` MUST update the backup in `DIR` from the profile (as `backup DIR`, 002) and in the same run merge the named sources into it; if there is no backup in `DIR`, it is created (requirements for `DIR` - 002, FR-012). Added sources MUST be written to the manifest: path, kind, state time, machine name and platform (if the source stores them), Viber version and schema version of each account, key scheme (for a profile; without the key and the machine id), time of adding, how many messages came from the source.
- **FR-002**: A source MUST be one of: a Viber profile directory (a profile copy with a `machine-id` file or another profile on this machine), a 002 backup directory, a decrypted SQLite copy.
- **FR-003**: (removed 2026-12-22: the backup in `DIR` is the base to which sources are added; there is no separate backup from several sources)
- **FR-004**: viberdb MUST merge the history of each source account only into the history of the same account (phone number) in the backup; a source account that is not in the backup MUST be added to the backup as a separate history; histories of different accounts MUST NOT be merged (002, FR-027). `--account` limits the merge to one account.
- **FR-005**: A message MUST be recognized by `token`; messages without `token` - by chat, time, direction, author, type and text. In the backup each message MUST occur once.
- **FR-006**: A group and a community MUST be recognized by the chat token; a one-to-one chat - by the phone number of the other person, otherwise by the Viber member id (the chat token of one-to-one chats is empty); a contact - by phone number, otherwise by the Viber member id. A one-to-one chat (or a chat without a token) that these keys do not find - one side knows the person only by the phone, the other only by the member id - MUST be found by its messages: the one chat of the backup that has messages of it (by `token`) is the same chat, and its person is the same contact (added 2026-12-27 after a live case: an old copy split a one-to-one chat in two).
- **FR-007**: The absence of a message in an added source MUST NOT count as a deletion.
- **FR-008**: When one message has different content, the later edit MUST win: a version with an edit mark goes before a version without one, of two edited ones - the one with the later edit, on a tie - the one from the source with the newer state; the record gets `edited`.
- **FR-009**: If in one source (profile, backup or added source) a message is deleted for everyone or marked "deleted in Viber" (002, FR-022), and another has its content, viberdb MUST keep the content (text and file) from any source that has it, with the mark "deleted in Viber" (general deletion rule, 002 FR-022). The mark time is the earliest time when the deletion was noticed: the mark of the source backup, otherwise the state time of the source in which the message is deleted.
- **FR-010**: Message time and chat and contact numbers in the backup MUST be stable: adding sources and later updates keep them. The message time MUST be the one with which it first got into the backup; if in another source the time of the same message differs by more than a minute, viberdb MUST print a warning in stderr with the `token` (without text).
- **FR-011**: Message files MUST be taken from any source that has them (by the `attachments` rules: path, name, size and MD5); an identical file is stored once.
- **FR-012**: After sources are added, the backup MUST stay a normal 002 backup: all its requirements (reading through `--backup`, the exceptions of 002 FR-004, `backup --check` and `--repair`, permissions, exit codes, summary) apply without changes. `info` with `--backup` MUST show the added sources from the manifest.
- **FR-013**: (removed 2026-12-22: `watch` and `events` with `--backup` - by 002, FR-004)
- **FR-014**: (removed 2026-12-22: the backup is a normal 002 backup, FR-012)
- **FR-015**: Adding an already added source again with no changes in it MUST NOT change the backup history or copy files again (as FR-007 in 002).
- **FR-016**: viberdb MUST open sources read-only and MUST NOT change them; `backup --add` MUST write only to the backup in `DIR` and to the viberdb cache.
- **FR-017**: (removed 2026-12-22: there is one kind of directory, the 002 backup)
- **FR-018**: The global `--machine-id`, `--key` and `--account` MUST apply to the profile and to each profile source; a source that needs a different machine id MUST be given as a profile copy with a `machine-id` file inside (001, User Story 2).
- **FR-019**: (removed 2026-12-22: `decrypt` with `--backup` - by 002, FR-004)
- **FR-020**: (removed 2026-12-22: a directory inside the Viber profile - by 002, FR-012)
- **FR-021**: (removed 2026-12-22: `backup --check` - by 002, FR-019)
- **FR-022**: (removed 2026-12-22: there is no `merge` command)
- **FR-023**: The backup MUST remember whether it saw a message in the profile (on a `backup` update) or got it only from an added source. The mark "deleted in Viber" with `deleted_for: me` for absence from the profile (002, FR-024) MUST go only to a message that the backup saw in the profile; a message only from an added source that is not in the profile stays without the mark (FR-007).
- **FR-024**: Without a profile on the machine, `backup DIR --add` MUST add only the named sources and print a warning in stderr that the profile was not found; exit code 0 if the sources are added. `backup DIR` without `--add` and without a profile - exit code 1, as in 002.
- **FR-025**: viberdb MUST merge into the backup the avatars of contacts and chats from any source that has them (profile or backup directory), by the rules for message files (002 FR-028, FR-011 here): an identical file is stored once, an avatar that is not in the backup is added, existing ones stay. From a source backup directory viberdb MUST merge the group membership log (002 FR-029, 008 FR-013): the source events are kept in the backup log, an event with the same member, chat, action and time MUST NOT be duplicated.
- **FR-027**: A contact found in both histories (FR-006) MUST keep the values the backup has; a field the backup leaves empty - the name in the address book (`Name`), the name the person gave in Viber (`ClientName`), the phone number, the Viber member ids - MUST be filled from the source when the source has it; a phone number or member id another contact of the backup has stays empty (Viber keeps them unique). The same holds for the previous history carried into the profile on every update (002): what the copy filled once stays. Added 2026-12-27 after a live case: a direct chat shown as "Unknown" on the laptop (no name in its profile) whose partner's Viber name only the work computer knew.
- **FR-026**: The reactions of a message that the backup saw in the profile MUST be taken only from the profile (002, FR-032); reactions from an added source MUST be added only to messages that the backup did not see in the profile (FR-023).
- **FR-028**: A message, chat or contact carried over (from an added source, or from the previous history of the copy) MUST come with what Viber keeps beside it: the state of its files (`DownloadFile`) and the metadata (`EventsMetaData`, `ChatsMetaData`, `ContactMetaData`); a row the history has stays. A message no profile showed, taken before without these rows, MUST get them when the source is added again, and a contact both histories have the metadata only the source knows; what the profile shows is not changed. Pending uploads (`UploadFile`) MUST NOT be carried over: Viber could send them. `forget` MUST remove these rows of a message (spec 020).

### Key Entities

- **Source**: a profile, a backup directory (one or more accounts) or a decrypted copy of one account; each has a state time (the last event or the state time of the backup).
- **Added source**: a source merged into the backup through `--add`; it is written in the backup manifest.
- **Message identity**: `token`, otherwise the set chat + time + direction + author + type + text.
- **Message origin**: whether the backup saw the message in the profile or got it only from an added source (the deletion mark depends on it, FR-023), and from which schema it came (002, FR-025).
- **Difference**: one message with different content in sources (edit, deletion for everyone, corruption); it is resolved by FR-008 and FR-009.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a source is added, the number of messages in the backup equals the number of distinct messages in the backup and the source; repeats by `token` - 0.
- **SC-002**: On synthetic data each difference rule (an edit in one source, edits in both, deletion for everyone, absence, a message without `token`, an edit event) gives the expected record for Viber 27.x and 29.x.
- **SC-003**: Ten repeated additions of the same source with no new data do not change the backup history and do not copy files (as 002, SC-002).
- **SC-004**: Adding a 100 MB source (without copying files) to a 100 MB backup finishes in 2 minutes on the owner's work machine.
- **SC-005**: `search` finds a message from any source in the backup exactly once.
- **SC-006**: Ten `backup DIR` updates after an old backup is added put no "deleted in Viber" marks on messages that came only from it.

## Assumptions

- Features 001 (own decryption) and 002 (backup, `--backup`) are ready; adding sources is a `backup` mode, storage and checking are the same; a series of backups by date and their retention are the job of the owner's backup system (002).
- The message `token` is a global id, not a number within the profile (checked on live profiles 2026-12-23): on the work machine (schema 69) and the laptop (schema 83) of one number it matched for all common messages except one (out of more than 120 000), and it is the same for the sender and the receiver. The chat token of one-to-one chats is empty on all checked machines (Linux 27.x and 29.7, Windows 29.9.2), so a one-to-one chat is recognized by the other person; all non-empty chat tokens (groups, communities, service chats) matched on both machines. The same pair (schemas 69 and 83) checks the merge of a source of another schema (002, FR-026).
- viberdb cannot tell "deleted for me" from "not loaded on this device", so absence in an added source does not give a deletion mark; messages that the owner deleted for himself on another machine stay in the backup.
- Earlier versions of edited text are not stored in the backup: they stay in the sources, and the backup comparison (012) shows them.
- A change of phone number is a different account; merging the history of one account into another is out of scope.
- A profile copy from another machine without a `machine-id` file: the `machine-id` file of that machine is put into it (FR-018), or a backup is first made from it (`viberdb --profile COPY --machine-id ID backup DIR2`), and then `DIR2` is added.
