# Feature Specification: Native decryption of the account database

**Feature Branch**: `001-native-decryption`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-23)

**Input**: User description: "viberdb decrypts the account database by itself, without an installed Viber, its libraries or a helper program: it reads the profile files as bytes, finds the key, applies the WAL journal, keeps a decrypted copy in a cache on disk and quickly syncs it with the live database page by page."

## Clarifications

### Session 2026-12-22

- Q: What to do if 5 attempts fail to read a consistent state of the live database? -> A: answer from the last consistent cache and warn in stderr that the data may lag behind.
- Q: What to do if the cache holds a cache of another format or files that this format does not know? -> A: an account cache that has no metadata, or whose metadata has another cache format version (data-model, "Account cache"), viberdb creates again from the live database, as if it were missing (FR-014); content of another format is not carried over and not read.
- Q: Which cache control options to keep? -> A: only `--refresh` (recreate the cache from scratch); remove `--max-age` and `VIBERDB_MAX_AGE`.
- Q: Before which commands to sync the cache? -> A: before every reading command: the general rule is that every reading command works with `--backup` and `--plain` and is available as an MCP tool, unless its specification names it as an exception (002 FR-003, 011 FR-002); the list of commands is not enumerated (owner decision 2026-12-22; FR-006).
- Q: How to read the unencrypted profile files (`config.db` and others)? -> A: the same way as the live database: without SQLite locks and without writes - as bytes or through an immutable snapshot (constitution, I) (agreed 2026-12-23; FR-018).
- Q: What to do if the encryption format is different on macOS or Windows? -> A: check the Mac mini and the VM before the plan; the feature is ready only when decryption works on all three platforms.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - History without an installed Viber (Priority: P1)

A user or an agent runs a viberdb command (`chats`, `messages`, `search`) on a machine that has a Viber Desktop profile, and gets the data, even if Viber is not installed on this machine, was removed or does not start.

**Why this priority**: All other commands depend on this; today the history is not available without an installed Viber and its libraries.

**Independent Test**: On a machine with a profile and without Viber (`/opt/viber`, `/Applications/Viber.app`, `%LOCALAPPDATA%\Viber` are missing), run `viberdb chats` and `viberdb messages <chat> --last 10`; compare the output with the output of the same command on the same database decrypted by the Viber driver.

**Acceptance Scenarios**:

1. **Given** a profile with one account and without an installed Viber, **When** the user runs `viberdb chats`, **Then** viberdb prints the chats of the account.
2. **Given** a running Viber that writes to the database, **When** the user runs `viberdb messages <chat>`, **Then** viberdb prints the messages, including the latest ones written to the WAL journal, and Viber keeps working without errors.
3. **Given** the key did not fit by any scheme, **When** the user runs any command, **Then** viberdb exits with exit code 1 and reports which key schemes were checked and how to set the machine id.

---

### User Story 2 - Profile copy and an old backup (Priority: P2)

The user opens a copy of a profile from another machine, or an encrypted backup of their profile made before the system was reinstalled, by setting the id of that machine.

**Why this priority**: After the system is reinstalled, the machine id changes, and an encrypted backup cannot be read without it; this is a real loss of history for the owner.

**Independent Test**: Copy the profile to another machine, run `viberdb --profile <copy> --machine-id <id of the source machine> chats`.

**Acceptance Scenarios**:

1. **Given** a copy of a profile and the id of the source machine, **When** the user runs a command with `--machine-id`, **Then** viberdb opens the history.
2. **Given** a copy of a profile with a `machine-id` file inside, **When** the user runs a command without `--machine-id`, **Then** viberdb takes the id from the file.

---

### User Story 3 - Decrypted copy to a file (Priority: P3)

The user writes the decrypted database to a plain SQLite file to open it with other programs.

**Why this priority**: It is needed less often than queries, but it is the only way to the history for third-party tools.

**Independent Test**: `viberdb decrypt -o history.db`, then `sqlite3 history.db "pragma integrity_check"`.

**Acceptance Scenarios**:

1. **Given** an available profile, **When** the user runs `decrypt -o FILE`, **Then** viberdb writes an SQLite file, accessible only to the owner, with the full history at the moment of the run.
2. **Given** `FILE` inside the Viber profile, **When** the user runs `decrypt -o FILE`, **Then** viberdb refuses and writes nothing.
3. **Given** an existing `FILE` that is not an SQLite database, **When** the user runs `decrypt -o FILE` without `--force`, **Then** viberdb refuses and the file does not change.

---

### Edge Cases

- A `sql` query that tries to write (`INSERT`, `VACUUM INTO`, `ATTACH`, `PRAGMA x=...`): refused with exit code 1, no file is created or changed.
- Viber writes to the database or the WAL journal during the read: viberdb reads again, up to 5 attempts; if this fails, it answers from the last consistent cache and warns in stderr that the data may lag behind (without a cache - an error).
- The WAL journal has an unfinished transaction: its changes are not visible.
- The WAL journal has frames of a past generation (after a Viber checkpoint): they are not applied.
- There is no WAL journal or it is empty: only the database file is used.
- The last transaction in the WAL journal made the database smaller: the extra pages are dropped.
- The encryption format is not recognized (another algorithm, a page reserve smaller than 12 bytes): viberdb reports this and prints no data.
- The database file is truncated or damaged: viberdb reports on which page the error is.
- The page size is not 4096 (the valid SQLite sizes are from 512 to 65536): decryption works.
- The profile has several accounts: the `--account` choice works.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST decrypt the account database without an installed Viber, its libraries or other programs.
- **FR-002**: viberdb MUST open the profile files read-only and MUST NOT take locks on them.
- **FR-003**: viberdb MUST try the keys in this order: `--key`, the `machine-id` scheme, the `username` scheme; a key fits if the first page after decryption starts with the SQLite header.
- **FR-004**: viberdb MUST apply from the WAL journal only the frames of finished transactions of the current journal generation, with checksum checks.
- **FR-005**: viberdb MUST get a consistent state: if the size or the modification time of the database or the WAL journal changed during the read, the read is repeated.
- **FR-006**: viberdb MUST keep a decrypted copy of the account database in a private cache (a directory for the owner only) and, before each command that reads the account history (all reading commands, the general rule - 002 FR-003, 011 FR-002; and also `decrypt`, `backup` and `watch`), bring it to the state of the live database.
- **FR-007**: `decrypt -o` MUST write the decrypted database to a file with owner-only permissions, with checks of free space and of an existing file (scenarios of User Story 3).
- **FR-008**: viberdb MUST exit with exit code 1 and a clear message if the encryption format is not recognized.
- **FR-009**: viberdb MUST NOT print the key to stdout, stderr or error messages.
- **FR-010**: The commands `get-viber`, `build-helper`, the option `--viber-dir`, the variable `VIBER_DIR` and the program `viberdb-unsee` MUST be removed.
- **FR-011**: `uninstall` MUST remove the viberdb cache together with the decrypted copies.
- **FR-012**: `info` MUST show the profile, the accounts, the key scheme, the number of events and the time of the last event, without information about the Viber installation.
- **FR-013**: Syncing the cache with the live database MUST decrypt and rewrite only the changed pages: database pages with another nonce and pages from the WAL journal.
- **FR-014**: If there is no cache or it is damaged, viberdb MUST create it again from the live database; an interrupted sync MUST NOT leave the cache in an inconsistent state.
- **FR-015**: `--refresh` MUST recreate the account cache from scratch; the option `--max-age` and the variable `VIBERDB_MAX_AGE` MUST be removed.
- **FR-016**: The `sql` command MUST stay: it runs an arbitrary query against the account cache and is useful for agents.
- **FR-017**: `sql` MUST only read: the query does not change the cache or temporary tables, does not attach other databases (`ATTACH`), does not write files (`VACUUM INTO`), does not change connection settings (`PRAGMA` with assignment) and does not load extensions; such a query ends with an error with exit code 1 and a message that `sql` only reads.
- **FR-018**: `config.db` and other unencrypted profile files that viberdb reads MUST be read the same way as the live database (FR-002): without SQLite locks and without writes, including no journal and `-shm` files created next to them - as bytes or through an immutable snapshot (constitution, I).
- **FR-019**: When `config.db` has no record of an account with a `viber.db`, viberdb MUST find the accounts by the directories of the profile named by a phone number, and open them with `--key` or a key that needs no activation time (`--user`, an unencrypted database). Without such a key the error MUST say that the activation time is missing and what to give. An account `config.db` does not know next to a known one is opened only when `--account` names it.

### Key Entities

- **Account database**: the file `viber.db`, a sequence of encrypted pages of one size; the page size and the reserve are open in the header.
- **WAL journal**: the file `viber.db-wal`; frames with a page number and an encrypted page, grouped into transactions.
- **Page**: a block of the database; holds encrypted data and an open nonce in the reserve.
- **Key**: the account secret; derived by a scheme from the machine id and the account creation time, or set by the user.
- **Cache**: a decrypted copy of the account database in the private viberdb directory; the data source for all queries; brought to the state of the live database before a query.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a machine without Viber, all query commands work with Viber Desktop 27.x and 29.x profiles on Linux, macOS and Windows.
- **SC-002**: For each checked database, the decryption matches the decryption by the Viber driver: `integrity_check` = ok, the same tables and the same row count in each table.
- **SC-003**: `viberdb chats` on a 100 MB database with a WAL journal finishes in 1 s in 95% of runs on the owner's work machine.
- **SC-004**: After one new message in the live database, the cache sync rewrites no more than 1% of the database pages.
- **SC-005**: 100 runs of `viberdb messages` in a row during an active chat finish without errors, and Viber runs without errors and without lost messages.
- **SC-006**: A query command with an up-to-date cache on a 100 MB database finishes in 0.2 s in 95% of runs.

## Assumptions

- Viber Desktop encrypts the SQLite database with SEE: AES-128-OFB, IV = page number (4 bytes, little-endian) + 12 bytes of nonce from the page reserve, no MAC; on the first page, bytes 16-23 are open (research `06-see-lab`, checked on 27.3 and 29.7, Linux; `06-see-lab` considered bytes 16-27 open, the static analysis of the codec on 2026-12-23 corrected this).
- The AES key is the first 16 bytes of the `PRAGMA hexkey` value that Viber derives by the `machine-id` scheme; for the `username` scheme - the password bytes after the `aes128:` prefix, repeated up to 16.
- The Viber databases on macOS and Windows are encrypted the same way: checked 2026-12-22 (Mac mini, macOS 15.7.5, Viber 29.9.2; Windows 11, Viber 29.9.2) - page 4096, reserve 12, the key is the first 16 bytes of the hexkey of the `machine-id` scheme; decryption with the WAL journal matched the decryption by the Viber driver on all tables. The feature is ready only when decryption works on all three platforms.
- Encryption does not depend on the schema version of the account database: 69 in Viber 27.x, 83 in 29.7 (Linux), 85 in 29.9.2 (Windows; the same tables as in 83) - checked on live profiles 2026-12-23; the schema tables are described by feature 014.
- The profile's `config.db` and `data.db` are not encrypted; they are read by FR-018.
- The WAL journal format is the standard SQLite format; the frame headers are not encrypted.
- Watching on top of the cache (`watch`, `events`, the deletion log) is feature 013; backups are feature 002.
