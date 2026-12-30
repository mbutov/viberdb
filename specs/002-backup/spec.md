# Feature Specification: History backup

**Feature Branch**: `002-backup`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-23); the live checks are done (task T033, 2026-12-27)

**Input**: User description: "The owner makes backups from the system cron. Before, he copied the encrypted Viber database, reinstalled the system and could no longer decrypt the old copy: the key is derived from the machine id, the id changed, and the messages were lost for him. The backup must be readable and searchable later without the original machine and without Viber (at least viewing and search through viberdb) and must keep not only the chat history but also the media and files of messages (received and forwarded). Runs without a person (cron): exit codes, no questions, a repeated run is safe; repeated runs copy only new files; how long to keep backups is up to the owner. The backup files are accessible only to the owner."

## Clarifications

### Session 2026-12-22

- Q: Should the backup be encrypted? -> A: no, not now. For the future: optional encryption in the age format (each backup file separately, with the recipient's public key - for cron; the owner keeps the private key separately; decryption also without viberdb, with the `age` utility).
- Q: Should messages deleted in Viber stay in the backup? -> A: yes: a message deleted in Viber stays in the backup with its previous text and file and the mark "deleted in Viber" (FR-022).
- Q: How to handle messages deleted in Viber in the export (003), the backup, when adding sources (`backup --add`, 004) and in the comparison (012)? -> A: one rule: a message deleted in Viber stays with its previous content and the mark "deleted in Viber" with the time when the deletion was noticed (FR-022).
- Q: What does `--force` do? -> A: one rule in all commands, as for `decrypt -o`: an existing target of the same kind that viberdb writes (here - the backup directory) is updated; everything else (a non-empty directory that is not a backup directory) - only with `--force` (FR-012).
- Q: Which commands work with `--backup`? -> A: the general rule: every reading command works with `--backup` and `--plain` and is available as an MCP tool (011), unless its specification names it as an exception; the exceptions for `--backup` and `--plain` are collected in FR-004 (FR-003).
- Q: A series of dated snapshots or one backup? -> A: one backup in `DIR` that is kept up to date: each run adds to it; a series of dated backups, if needed, is made by the owner's backup system on top of `DIR`.
- Q: Should the viberdb executable go into the backup? -> A: no: the history is a plain SQLite database, any SQLite program opens it.
- Q: What remains if a backup update was interrupted? -> A: the previous backup, intact, possibly with extra files; `backup --check --repair` finds and removes the extra files.
- Q: What metadata about the source does the backup keep? -> A: the viberdb version, the machine name and platform, for each account - the Viber version (`Settings.ViberVersion`), the schema version (`Versions`), the key scheme (without the key and the machine id), and also the history of schema migrations and the schema each message came from (FR-017, FR-025).
- Q: In which schema is the backup history kept if Viber was updated (27.x -> 29.x) or the sources have different versions? -> A: in the latest available schema: the history of each account is migrated to the newest schema version from the profile and the sources that viberdb knows; the previous history is kept as a separate file (owner decision 2026-12-22; FR-025, FR-026).
- Q: Several accounts in a profile (two phones)? -> A: the backup keeps the history of each account separately; the histories of different accounts are never merged (owner decision 2026-12-22; FR-001, FR-027).
- Q: Are avatars part of the backup? -> A: yes: the chat export (003) and the contacts export (006) from the backup need them (owner decision 2026-12-23; FR-028).
- Q: Does the backup keep the history of group membership? -> A: yes: changes of the member lists noticed during updates, and members who left (owner decision 2026-12-23; FR-029, 008 FR-013).
- Q: The system was reinstalled, Viber restored only part of the history, the backup is updated in the same `DIR`: what counts as deleted? -> A: as in 012: a message that is not in the profile gets the mark "deleted in Viber" only if it is not older than the oldest message of the account in the profile; older ones stay in the backup without the mark (FR-024).

### Session 2026-12-23

- Q: Which schema versions does Viber have? -> A: 69 in 27.x, 83 in 29.7 (Linux), 85 in 29.9.2 (Windows); schema 85 has the same tables as 83; viberdb supports 69, 83 and 85 (checked on live profiles 2026-12-23; FR-017, FR-026).
- Q: Can viberdb itself migrate the history 69 -> 83? -> A: yes: the migration was reconstructed from the Viber 29.7 binary and reproduced with our own queries; on the laptop copy the result fully matched Viber's own steps; Viber's SQL is not copied (checked on live profiles 2026-12-23; FR-025, FR-026, 014 FR-010).
- Q: What does the backup do with removed reactions? -> A: it keeps the current reactions, like the profile: a removed reaction is dropped without a mark; the removal is visible by comparing backups (owner decision 2026-12-23; FR-032).
- Q: Does Viber's cleanup of communities (the last 100 events remain) count as deletion? -> A: no: a message that disappeared in a community and is older than the oldest one left there (not counting pinned ones) is not a deletion: no mark, no `deleted` event, no entry in `diff`, in the backup it stays a normal message (owner decision 2026-12-23; FR-033, 012, 013).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - History that outlives the machine (Priority: P1)

The owner runs `viberdb backup DIR` from cron. Months later, on a reinstalled system or on another machine, without Viber and without the old machine id, he opens the backup (`viberdb --backup DIR chats`, `messages`, `search` or any SQLite program) and sees the history as it was at the last backup update, together with the messages that were deleted in Viber during that time.

**Why this priority**: This is exactly the loss that already happened to the owner: an encrypted copy without the key is useless. Without a readable history the rest makes no sense.

**Independent Test**: Make a backup with `--no-files`; on a machine with another id and without Viber (or after deleting the profile) run `viberdb --backup DIR chats`, `messages <chat> --last 50`, `search <word>` and compare the output with the output of the same commands on the live profile at the time of the backup.

**Acceptance Scenarios**:

1. **Given** a Viber profile and an existing empty directory `DIR`, **When** cron runs `viberdb backup DIR`, **Then** a backup with the decrypted history of all profile accounts appears in `DIR`, a summary is in stdout, exit code 0, no questions.
2. **Given** a backup in `DIR` and a machine without Viber, without the profile and with another machine id, **When** the owner runs `viberdb --backup DIR search "invoice"`, **Then** viberdb finds messages the same way as on the live profile at the last backup update.
3. **Given** a backup in `DIR`, **When** the owner opens its history with a normal SQLite program, **Then** the file opens without a key or password.
4. **Given** `DIR` does not exist (for example, the external disk is not connected), **When** cron runs `viberdb backup DIR`, **Then** viberdb ends with exit code 1 and creates nothing.
5. **Given** a backup in `DIR` and a message that was deleted in Viber after it, **When** cron runs `backup DIR` again, **Then** the message stays in the backup with its previous text and file and the mark "deleted in Viber".

---

### User Story 2 - Media and message files in the backup (Priority: P2)

The backup keeps message files: photos, videos, voice messages, documents, received, sent and forwarded, and thumbnails. A repeated run copies only new files; a file that disappeared from the machine stays in the backup.

**Why this priority**: The owner directly named media as part of the history; but text and search are useful without them too, so P2.

**Independent Test**: Make a backup, receive two new files in Viber, run `backup` again: only these two files and the history are written; `viberdb --backup DIR attachments <chat> --copy-to ./out` gets them from the backup.

**Acceptance Scenarios**:

1. **Given** messages with files that are on the machine, **When** the owner runs `backup DIR`, **Then** the backup contains these files, and `viberdb --backup DIR attachments <chat>` shows their paths inside the backup.
2. **Given** a backup in `DIR` and no new files, **When** the owner runs `backup DIR` again, **Then** the files are not read or copied again.
3. **Given** a message file is in the backup but was deleted from the machine (by the owner or by Viber), **When** the owner runs `backup DIR`, **Then** the file stays in the backup.
4. **Given** a file that Viber did not download on this machine, **When** the owner runs `backup DIR`, **Then** the file is counted in the summary as missing, and the exit code is 0.

---

### User Story 3 - Checking and repairing the backup (Priority: P3)

The owner (or cron after the backup) checks that the backup is intact: the history opens, the files are in place and match the manifest; after an interrupted update he removes the extra files.

**Why this priority**: A backup that nobody checked may turn out broken exactly when it is needed; but this is an addition to the backup itself.

**Independent Test**: Corrupt one file in the backup and run `viberdb backup --check DIR`: code 1 and the path of the corrupted file in stderr; on an intact backup code 0. Interrupt an update after the files are copied: `backup --check` reports extra files, `backup --check --repair` removes them.

**Acceptance Scenarios**:

1. **Given** an intact backup, **When** the owner runs `viberdb backup --check DIR`, **Then** exit code 0.
2. **Given** a backup in which a file was changed or deleted, **When** the owner runs `viberdb backup --check DIR`, **Then** viberdb lists in stderr the paths of the problem files inside the backup (without message text) and ends with exit code 1.
3. **Given** a backup after an interrupted update, with files not listed in the manifest, **When** the owner runs `viberdb backup --check --repair DIR`, **Then** viberdb removes these files, lists them in stderr and ends with exit code 0 if there are no other problems.
4. **Given** a backup in which a file from the manifest is missing while the machine has it, **When** the owner runs `viberdb backup --check --repair DIR`, **Then** viberdb copies it again; if the file is not on the machine either, it stays in the problem list and the exit code is 1.

---

### Edge Cases

- Viber writes to the database during the backup: the history is taken from the same consistent state as the queries (001); if this worked only from an outdated cache, the backup is updated from it, the state time is written to the manifest, a warning goes to stderr, exit code 0.
- A second run on the same `DIR` while the first one is running (cron overlapped): the second one ends with exit code 1 and changes nothing.
- The run is interrupted (power off, process killed): the previous backup is intact (the history and the manifest are the previous ones), `DIR` may contain new files that are not in the manifest; the next run or `backup --check --repair` reuses or removes them.
- Not enough space: viberdb checks it before writing, ends with exit code 1, the previous backup is intact.
- Viber is downloading a file during the backup (the size does not match the size in the message): the file counts as not downloaded yet, the next run takes it.
- The file of a sent message was moved or deleted from the disk: it stays in the backup if it was copied before, otherwise it is missing.
- The file name from the sender contains `/`, `..`, control characters or is not valid on the file system of `DIR`: viberdb builds the file name in the backup (FR-020), the original name is written in the manifest.
- `DIR` is not empty and is not a viberdb backup directory: without `--force` refusal, code 1; with `--force` `DIR` becomes a backup directory, other files in it are not touched.
- `DIR` is inside the Viber profile: refusal, code 1, also with `--force`.
- The history did not change since the last run: the history is not rewritten.
- Viber was updated and the database schema became newer (for example, 69 -> 83): the backup history is migrated to the new schema, the previous one is kept as a separate file (FR-025, FR-026).
- The database schema is newer than all that viberdb knows: the profile history is kept as is in a separate file, code 1, a hint to update viberdb (FR-026).
- The owner logged out of one of the accounts: its history stays in the backup without deletion marks (FR-027).
- After a system reinstall Viber restored the history only from some date or did not restore it at all, and the backup is updated in the same `DIR`: messages before the oldest message of the profile stay in the backup without a mark, new messages are added (FR-024).
- The key did not fit or the profile has no accounts: code 1, the backup does not change.
- A copy of a profile from another machine (`--profile` and `--machine-id`, 001): the backup is made the same way; this is how an old encrypted copy is saved if the id of that machine is known.
- The backup was made from a Viber version whose support a new viberdb dropped (constitution, VIII): any SQLite program still opens the history.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `backup DIR` MUST create a backup in the directory `DIR` or update the existing one: the decrypted history of each profile account (or only `--account`), the list of accounts, message files, the manifest and a short backup description. `DIR` holds one backup; a series of dated backups is up to the owner's backup system on top of `DIR`.
- **FR-002**: The backup MUST be readable without the original machine, Viber, the profile, the key and the machine id: the history is kept as a plain SQLite file without encryption; the key and the machine id MUST NOT be written to the backup.
- **FR-003**: The global option `--backup PATH` MUST open the backup for every reading command (general rule: every command that only outputs history data works with `--backup` and `--plain` and is available as an MCP tool, unless its specification names it as an exception; the exceptions for `--backup` and `--plain` - FR-004). The records MUST match the records of the live profile at the last backup update, except the paths to files, which point inside the backup, and the messages kept with the mark "deleted in Viber" (FR-022, FR-023).
- **FR-004**: Exceptions from the general rule for `--backup` and `--plain`: `watch`, `events` and `decrypt` with `--backup` MUST end with exit code 1 and an explanation; `backup` with `--backup` or `--plain` MUST refuse with exit code 1 (the source of a backup is only the profile). With `--plain`: `watch` MUST end with exit code 1 (a decrypted copy does not change; `events --after` reads it), `events --wait` MUST return at once, without waiting (013 FR-021), `decrypt` MUST end with exit code 1 (the copy is already decrypted). `diff` with `--backup` or `--plain` MUST end with exit code 1 (012 FR-014): its sources are arguments. The sources of `backup --add` (004) are arguments too. The writing commands `export` (003) and `contacts -o` (006) MUST work with `--backup` and take message files and avatars from the backup.
- **FR-005**: The backup MUST contain message files (photos, videos, voice messages, documents; received, sent and forwarded) and thumbnails, found by the `attachments` rules (saved path, download folders, size and MD5). Files that are not on the machine MUST be counted in the summary as missing and MUST NOT be an error.
- **FR-006**: viberdb MUST NOT delete from the backup the history and files that are in it, except extra files by `--repair` (FR-019); a file once copied to the backup MUST stay in it, even if it disappeared from the machine.
- **FR-007**: A repeated run MUST NOT copy or read again files that are already in the backup and did not change (the same size and modification time on the machine); the history MUST be rewritten only if it changed.
- **FR-008**: (removed 2026-12-22: there is no series of self-contained snapshots anymore, see FR-001; the rule that viberdb does not delete history and files from the backup is in FR-006)
- **FR-009**: The update MUST be built so that after an interruption at any moment the previous backup stays intact: the history changes in one atomic step - one SQLite transaction in the current file, or a new file that the manifest names after one rename - and the manifest is replaced in one rename after it; files written by an interrupted run but not included in the manifest are extra and do not break the backup. An interruption between the two steps leaves the new history with the previous manifest: a mark in the account directory says so, `--backup` reads the copy, and the next run or `--repair` records the history in the manifest (amended 2026-12-29, #288: before, every update wrote the whole history anew). An update of the history MUST write only what changed, except the first history, a change of the schema, added sources, and messages that leave the copy.
- **FR-010**: `backup` MUST work without a terminal and without questions: code 0 on success, 1 on error; stdout has a summary for each account in the `--format` format: `account`, `path` (backup path), `state` (state time), `messages` (messages in the history), `new_messages`, `files` (files copied by this run), `missing_files` (missing on the machine), `deleted` (messages with the mark "deleted in Viber"), `bytes` (written volume); `messages`, `files`, `bytes` are common summary names (005 FR-012); on success without warnings stderr is empty.
- **FR-011**: No more than one run MUST write to the same `DIR` at a time; the second one MUST end with exit code 1 without changes.
- **FR-012**: `DIR` MUST already exist; viberdb MUST refuse (code 1) if `DIR` does not exist or if it is inside the Viber profile, the one read or the one Viber uses on this machine (also with `--force`). A non-empty `DIR` that is not a viberdb backup directory MUST be accepted only with `--force` (the general `--force` rule): viberdb adds the backup directory marker and the backup to it and does not touch other files.
- **FR-013**: viberdb MUST check the free space before writing and, if it is not enough, end with exit code 1 without changing the previous backup.
- **FR-014**: The backup directories and files MUST be accessible only to the owner (0700 and 0600 on Linux and macOS, owner ACL on Windows); from the profile settings only the list of accounts (phone, name, default account) goes into the backup. The backup is not encrypted: disk or upload encryption is up to the owner.
- **FR-015**: `backup` MUST read the profile and message files read-only and MUST NOT write anywhere except `DIR` and the viberdb cache.
- **FR-016**: `--no-files` MUST update only the history, without files and thumbnails.
- **FR-017**: The backup manifest MUST contain: the state time and the time of the last update; the viberdb version; the machine name and platform from which the backup was updated; for each account - the phone, the Viber version that last wrote to the database (`Settings.ViberVersion`), the database schema version (the last row of the `Versions` table, for example 69 in 27.3, 83 in 29.7 and 85 in 29.9.2), the scheme of the key that opened the database (`machine-id`, `username` or `--key`; the key itself and the machine id are not written), the number of messages; the history of schema migrations (FR-025); for each file - the path in the backup, the original name, the size, MD5 and the message token. The backup description (in English and Russian) MUST explain how to read the backup with viberdb and without it.
- **FR-018**: (removed 2026-12-22: the viberdb executable is not put into the backup - any SQLite program opens the history.)
- **FR-019**: `backup --check DIR` MUST check the backup: the integrity of the history, the presence, size and MD5 of each file from the manifest, files that are not in the manifest; code 0 if everything is intact, otherwise 1 and the list of problem paths in stderr without message text. `--repair` MUST remove files that are not in the manifest and copy again manifest files that are missing or corrupted in the backup, if they are on the machine with the same size and MD5; after the repair code 0 if no problems remain.
- **FR-020**: The names of message files in the backup MUST be built the same way as the names of attachment copies in the export (003, FR-006): from the time and the id of the message and a safe extension, without the file name and other data from the conversation, and MUST NOT change between runs; the original name MUST be written to the manifest (and stays in the `file_name` field of the records). The files also open without viberdb: the extension is kept.
- **FR-021**: `uninstall` MUST NOT touch backup directories.
- **FR-022**: A message deleted in Viber (for everyone or for me) after it got into the backup MUST stay in the backup with its previous text and file and the mark "deleted in Viber" with the time when the deletion was noticed. This is the general rule for deletions: the export (003), adding sources (`backup --add`, 004) and the comparison (012) do the same.
- **FR-023**: The mark "deleted in Viber" (FR-022) MUST be kept in the backup history in a separate viberdb table `ViberdbDeleted` next to the Viber tables: the message row in the Viber tables is the previous one, and `ViberdbDeleted` has the message (`EventID` in the backup history and `Token`), the time when the deletion was noticed, and `DeletedFor`. In message records from the backup (`--backup`) and in the JSON Lines of the export (003) the mark MUST be output as the fields `deleted_in_viber` (local time when the deletion was noticed, in the form of the `time` field) and `deleted_for` (`everyone` - deleted for everyone, `me` - disappeared from the profile: deleted for me, the chat was cleared or the history did not load); records without the mark do not have these fields. The table is described in `docs/{en,ru}/schema.md` (section "viberdb tables in a backup copy") together with the implementation of this feature.
- **FR-024**: A backup message that is not in the profile MUST get the mark "deleted in Viber" (FR-022) with `deleted_for: me` only if its time is not earlier than the oldest message of the same account in the profile; an older such message MUST stay in the backup without the mark. If the profile account has no messages, no missing message gets the mark. This is the same period rule as in the backup comparison (012, FR-005): after a system reinstall with a partly restored history the backup keeps growing without false deletions.
- **FR-025**: If the history of an account in the backup is migrated to another schema version (FR-026), the backup MUST keep the history of the previous schema unchanged as a separate file in the backup, write the migration to the manifest (time, schema before and after, path of the kept history) and remember for each message which schema it came from.
- **FR-026**: The history of each account in the backup MUST be kept in the newest schema version that viberdb knows, out of the versions of the profile and the sources (004). If the profile was updated to a newer known schema, the backup history MUST be migrated to it on the next run (FR-025); history in an older schema (an old backup, a `--add` source) MUST be migrated to the backup schema when merged in; the backup MUST NOT be migrated to an older schema. If the profile schema is newer than all that viberdb knows, `backup` MUST keep the decrypted profile history as is as a separate file in the backup, without merging it, write this to the manifest and end with exit code 1 with a hint to update viberdb; the backup history does not change in this case. Of the databases kept aside this way the last one of each day MUST stay, for the last 7 days: the continuous backup (018) comes here after every change.
- **FR-027**: The backup MUST keep the history of each account separately and MUST NOT merge the histories of different accounts, including messages that the owner's accounts wrote to each other (such a message is in both histories). An account that is no longer in the profile (the owner logged out of it) MUST stay in the backup unchanged and without "deleted in Viber" marks; an account that appeared in the profile MUST be added to the backup.
- **FR-028**: The backup MUST contain the avatars of contacts and chats found in the profile (where they are - Assumptions), with the same rules as message files: they are copied once, an avatar once copied stays (FR-006), the name in the backup is by the contact or chat id, without names from the conversation (as 003, FR-017), each one is written in the manifest; a new avatar of the same contact or chat is added, the previous one stays. If a contact or chat has several avatars in the backup, the chat export (003 FR-020) and the contacts export (006 FR-014) MUST take the newest one - the last one added to the backup.
- **FR-029**: The backup MUST keep a log of group membership: on each update the changes of the member lists of chats are written with the time when they were noticed, and members who left stay in the backup (008, FR-013 - FR-015). The log is kept in the backup history in a viberdb table next to `ViberdbDeleted` and is described in `docs/{en,ru}/schema.md` together with the implementation.
- **FR-030**: The backup history MUST keep, next to the Viber tables and without changing them, the following viberdb data: the "deleted in Viber" marks (`ViberdbDeleted`, FR-023); the origin of each message - whether the backup saw it in the profile or got it only from an added source (004 FR-023), and which schema it came from (FR-025); the group membership log (FR-029). There is no other viberdb data in the backup history; the full list is described in `docs/{en,ru}/schema.md` (014 FR-012) together with the implementation.
- **FR-031**: `info` with `--backup DIR` MUST output the data of the backup manifest (FR-017): the state time and the time of the last update, the viberdb version, the machine name and platform, for each account - the phone, the Viber version (`viber_version`), the schema version (`schema_version`, 014 FR-008), the key scheme and the number of messages, the schema migrations (FR-025) and the added sources (004 FR-012); without message text.
- **FR-032**: Reactions in the backup MUST repeat the current reactions of the profile: a reaction removed or changed in the profile is removed or changed in the backup on update without a mark (a reaction is not message content, and Viber itself keeps only the current reaction of a person to a message). For a message that is not in the profile (mark "deleted in Viber" or outside the profile period, FR-024), the reactions in the backup stay as they were. The removal of a reaction is visible by comparing two backups of different dates (012, FR-006).
- **FR-033**: A community message that is not in the profile MUST NOT get the mark "deleted in Viber" if it is older than the oldest event left in this community in the profile (not counting pinned ones): this is Viber's cleanup, not a deletion; in the backup it stays a normal message. Disappearances in a community inside the remaining period - by FR-024. This is the same period rule as FR-024, applied to each community separately. Contacts that Viber deleted during the cleanup stay in the backup.

### Key Entities

- **Backup directory**: the directory `DIR` that the owner created and specified; it holds one backup; the viberdb backup directory marker tells it apart from another directory.
- **Backup**: a history backup that is kept up to date: the decrypted history of each account (with "deleted in Viber" marks), the list of accounts, message files and thumbnails, avatars of contacts and chats, the manifest, the description.
- **Manifest**: what was copied and when: time, versions of viberdb, Viber and the schema, machine and platform, key scheme, accounts, schema migrations, counters, files with the original name, size, MD5 and message token; it changes together with the history; `--check`, `--repair` and repeated runs work by it.
- **Message file**: a photo, video, voice message or document file, or a thumbnail, linked to a message; copied, not copied yet or missing.
- **Summary**: a record of the run result for the owner and cron.
- **viberdb data in the backup history**: deletion marks, message origin, group membership log (FR-030).
- **Mark "deleted in Viber"**: a row of the backup table `ViberdbDeleted` - the message, the time when the deletion was noticed, and for whom it was deleted; in records - the fields `deleted_in_viber` and `deleted_for`.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a machine without Viber, without the profile and with another machine id, the output of `chats`, `messages` and `search` on the backup matches the output on the live profile at the last backup update (except paths to files and messages with the mark "deleted in Viber") for Viber 27.x and 29.x on Linux, macOS and Windows.
- **SC-002**: A repeated run without new messages and files on a profile with a 100 MB database and 20 000 files with a total size of 10 GB finishes within 10 s and writes nothing to `DIR`.
- **SC-003**: After N new files a repeated run writes these N files, the history and the manifest and nothing else.
- **SC-004**: Every file found on the machine at the time of the backup is in the backup with the same size and MD5; `backup --check` on a just updated backup ends with exit code 0.
- **SC-005**: In 20 runs interrupted at a random moment, the backup stays readable with the previous history and manifest; after `backup --check --repair`, `backup --check` ends with exit code 0, and the next run succeeds.
- **SC-006**: All backup directories and files are accessible only to the owner (permission check on Linux and macOS, ACL on Windows).
- **SC-007**: The owner, who has only the backup directory, opens the history in it and finds the needed message without network access and without documentation outside the backup.

## Assumptions

- Feature 001 is ready: viberdb itself decrypts the database, keeps a cache and opens a decrypted copy through `--plain`; the backup takes the history from the same consistent state.
- The backup is cumulative: messages deleted in Viber and files that disappeared from the machine stay in it. Adding other sources (old backups, backups from other machines) is `backup --add`, feature 004.
- A series of dated backups and how long to keep them is up to the owner's backup system (file system snapshots, restic, borg and the like on top of `DIR`); viberdb keeps one up-to-date backup.
- The history is rewritten in full when it changed (about the database size per run); message files are copied once.
- Files that Viber did not download on the machine cannot be saved: viberdb does not go to the network for data (constitution, II) and does not ask Viber to download them.
- By default all profile accounts go into the backup; `--backup` selects the account the same way as the profile: `--account` or the default account.
- Schema versions of an account database: 69 (Viber 27.x), 83 (29.7, Linux), 85 (29.9.2, Windows; the same tables as 83); these are the ones viberdb knows (014 FR-001).
- The 69 -> 83 migration (FR-025, FR-026) was reconstructed from the Viber 29.7 binary and reproduced with our own queries (checked on live data 2026-12-23): on the laptop copy in schema 69 our own migration gave the same history tables as applying Viber's steps one by one, and compared with the database that Viber 29.7 migrated itself, only the data that changed later differs. During the migration Viber loses: the read-status and message lifetime columns, the tables `Calls` (the call kind and status codes move to `Info`, the duration - to the event) and `LikeRelation` (of the likes, only the last reaction of each person to a message remains), events of all kinds except messages and calls (types 0 and 1); the sticker number, the voice message id and the message subject move to `Body`. That is why the previous history is kept as a separate file (FR-025). viberdb writes its own migration itself, Viber's SQL is not copied (014 FR-010).
- Viber 29.x cleans up communities at every start (found in the 29.7 binary and visible in the laptop data 2026-12-23): in each community only the last 100 events remain (except pins and messages not sent yet), older ones are deleted, then contacts not from the address book that have no events left are deleted. Such disappearances do not count as deletions (FR-033).
- Avatars in the profile (checked on live profiles 2026-12-23, Linux 27.x and 29.7, Windows 29.9.2): a contact avatar is the profile file `<account>/Avatars/<Contact.DownloadID>` (JPEG without extension), a group picture is `<account>/Icons/<ChatInfo.IconID>.jpg`, a private chat has the avatar of the other person instead of a picture. Viber downloads avatars as they are shown, so only a small part of contacts have files; the backup keeps the ones that were found (FR-028).
- The backup does not include: the encrypted database (exactly the one that cannot be read without the old machine), the viberdb executable, sticker images, the other Viber settings.
- Restoring the history into Viber is out of scope: viberdb does not write to the profile (constitution, I).
- Uploading the backup to other machines and to the cloud is up to the owner's tools on top of `DIR`; viberdb writes only to a local path.
