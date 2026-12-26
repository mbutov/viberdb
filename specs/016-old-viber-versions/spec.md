# Feature Specification: Old Viber versions, including those with an unencrypted database

**Feature Branch**: `016-old-viber-versions`

**Created**: 2026-12-23

**Status**: Implemented (2026-12-25)

**Input**: User description: "viberdb must support old viber versions too, even if they are not encrypted. all schemas and migrations between them must be described in the documentation"

## Clarifications

### Session 2026-12-23

- Q: Which Viber versions to support? -> A: old ones too, including those with an unencrypted database; the lower bound is the oldest version that can be installed and checked live (constitution, VIII); now this is Viber 13.9.1.10 for Windows (owner decision 2026-12-23; FR-001).
- Q: What to describe in the documentation? -> A: all schemas and all migrations between them (owner decision 2026-12-23; FR-006, 014 FR-001, FR-002).
- Q: Is the database of old versions encrypted? -> A: in Viber 13.9.1.10 (Windows) `viber.db` is plain SQLite: header "SQLite format 3", page reserve 0, `user_version` 0, one row `13.9.0.2` in `Versions` (observed 2026-12-23, Windows 11 VM); from which version SEE starts is found out by research (Assumptions).
- Q: From which version does Viber encrypt the database? -> A: it depends on the profile, not only on the version. A new Viber profile for Windows is encrypted starting with 21.6 (18.8 has no encryption code; 19.x and 20.x are not checked). A profile updated from an old version stays plain SQLite: Viber converts an existing open database to SEE only if the server turned on the `DesktopDBEncryption` flag for the account (Viber keeps it in `config.db`, `UserSettings.SecuredData`) and the database is not larger than a set size. The conversion is done with a new file: a copy, a key change on the copy, a rename to `viber.db`. Without the flag the whole chain 13.9.1.10 -> 27.3.0 on one profile stayed open (research (2026-12-23): Windows 11 VM and analysis of the binaries; FR-002, FR-009).
- Q: What key does a new database of old versions have? -> A: Windows 21.6-26.0: hex(`aes128:` + the reversed SID of the Windows user in string form); Windows 26.8.4 and newer, Linux 27.3 and 29.7: the `machine-id` key scheme (from the binaries; for Windows 21.6 checked 2026-12-23: a new profile after activation is encrypted, reserve 12, the current viberdb opened it with the `username` key scheme with the SID instead of the user name, schema 40; FR-010).
- Q: How do schemas 13.9-69 differ? -> A: the history tables are the same (`Events`, `Messages`, `Calls`, `LikeRelation` and others). The differences are `Versions` (5 columns before step 18), `ContactMetaData` (from 49), `Messages.SelfReaction` and `PrevSelfReaction` (from 51), the `Contact` columns (`ViberContact` before 24, `EncryptedNumber` and `VID` before 63), indexes and triggers. The migration steps are the same in all Viber versions, so the result depends only on the step at which the database stopped. The schema after 27.3.0 matched schema 69 in tables, columns, types, defaults and indexes (research (2026-12-23); FR-005, FR-006).
- Q: On which schemas does the database stay with the user? -> A: Windows: `13.9.0.2` (string), 18, 40, 48, 51, 59, 60, 67, 69; `user_version` is always 0; the Viber chain is 145 string steps `3.1.0.0`-`17.7.1.0`, then 18-83 (FR-001).
- Q: What does a database look like that Viber converted to SEE by the server flag? -> A: the same cipher AES-128-OFB, but page reserve 0: in the vector after the page number there are 12 zero bytes instead of the nonce. Viber 27.3 for Windows converted an open schema 69 database this way and works with it. The conversion was started by hand: `UserSettings.SecuredData` = 10 was written in `config.db`. The key is the `machine-id` key scheme, and the MachineGuid is taken without `{`, `}`, `-` and `/`. The whole database with WAL was decrypted, `integrity_check` ok. A new Viber database always gets reserve 12, an in-place conversion does not add a reserve (checked 2026-12-23: Windows 11 VM and analysis of `qsqlite.dll`; FR-012, FR-013).
- Q: Which bytes of the first page are open? -> A: only 16-23. Bytes 24-27 (the change counter) are encrypted, like the whole page; the earlier conclusion "16-27 are open" was a coincidence: SQLite reads the counter from the ciphertext and writes it back +1 (analysis of `qsqlite.dll` Windows 21.6-27.3 and Linux 29.7, 2026-12-23; fixed in the 001 code).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - History of an old Viber (Priority: P1)

The user has an old Viber whose database is not encrypted, or is encrypted but in an old schema. He runs `viberdb chats`, `messages`, `search` and gets the same history that he sees in Viber.

**Why this priority**: This is the requirement itself; without it viberdb fails for part of the users.

**Independent Test**: Synthetic databases of each supported old schema (plain SQLite and SEE); the output of the reading commands matches the expected one.

**Acceptance Scenarios**:

1. **Given** a Viber profile with a schema older than 69 and an unencrypted database, **When** the user runs reading commands, **Then** they print the history as for schema 69, and `info` shows the schema version and that the database is not encrypted.
2. **Given** an unencrypted database that Viber keeps writing to, **When** the user repeats the command, **Then** viberdb sees the new messages without opening the live files as an SQLite database (constitution, I).
3. **Given** a database of an unknown schema, **When** the user runs a command, **Then** viberdb names the schema number and says that it is not supported, exit code 1.

---

### User Story 2 - Backup of an old profile (Priority: P2)

The user makes a backup (002) from an old profile, and later from the same account after a Viber update.

**Why this priority**: The backup is kept in the latest available schema (002 FR-026); without migration of old schemas it cannot be built.

**Independent Test**: A backup from a synthetic database of each old schema, then an update from a database of the new schema: the history is not lost, `previous/` contains the history before the migration.

**Acceptance Scenarios**:

1. **Given** a profile of an old schema, **When** the user makes a backup, **Then** the backup history is migrated to the latest schema that viberdb knows, and the previous history is in `previous/` (002 FR-025).

---

### User Story 3 - Schemas and migrations in the documentation (Priority: P2)

An agent or a developer writes a query to a database of an old schema or checks a migration, and finds this schema and its difference from the neighboring ones in the documentation.

**Why this priority**: Owner decision: all schemas and migrations are described.

**Independent Test**: For each pair of neighboring supported schemas the documentation names the added, removed and changed tables and columns and the data transfer.

**Acceptance Scenarios**:

1. **Given** any supported schema, **When** the agent opens `viberdb docs schema`, **Then** it finds its tables and columns and the migration step to the next schema in our own words.

---

### Edge Cases

- Viber moves from plain SQLite to SEE during an update: viberdb notices the change of the file format and rebuilds the cache.
- An unencrypted database without WAL mode (rollback journal): viberdb reads the file as bytes and does not see a partly written transaction.
- A Viber version that cannot be installed or that the server does not let in: its schema is described from the binary with the mark "not checked on data" (014 FR-003), and support is not claimed.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST read the history of each Viber Desktop version that can be installed and checked live, starting with the oldest such version (now 13.9.1.10 for Windows, schema `13.9.0.2`), on all platforms where this version was released and checked.
- **FR-002**: viberdb MUST read an unencrypted Viber database and its WAL journal the same way as an encrypted one: as bytes, without opening the live files as an SQLite database and without locks (constitution, I), through the same cache with a page-by-page check (001); how to find the changed pages without the SEE nonce is decided by the plan.
- **FR-003**: viberdb MUST detect the file format (plain SQLite or SEE) and the schema version by itself, without hints from the user; `info` MUST show both values (014 FR-008).
- **FR-004**: Reading commands MUST give the same record fields for old schemas as for schema 69; a field that the old schema does not have MUST be empty, not made up.
- **FR-005**: The backup (002) MUST migrate the history of an old schema to the latest schema that viberdb knows, by steps reconstructed from the Viber binaries and checked on data (002 FR-025, FR-026).
- **FR-006**: The documentation MUST describe each supported schema and each migration between neighboring schemas in our own words (014 FR-001, FR-002, FR-010): tables, columns, indexes, data transfer and what Viber drops during the migration.
- **FR-007**: The list of supported Viber versions and schemas MUST be in the documentation (constitution, VIII).
- **FR-008**: Tests MUST cover each supported schema with synthetic databases in both formats in which it occurs (constitution, VI).
- **FR-009**: viberdb MUST notice that Viber replaced the open database with an encrypted one (a new file after the conversion by the server flag) and rebuild the cache without the user's help.
- **FR-010**: The `username` key scheme on Windows MUST be built from the string SID of the user, not from the name; otherwise a new Viber 21.6-26.0 profile does not open.
- **FR-011**: The `messages` command MUST show calls the same way in all supported schemas: now in schema 69 and older a call (`Events.Type` 1 with a `Calls` row) is not printed, while in 83 and 85 it is printed (related to 009).
- **FR-012**: viberdb MUST read an encrypted database with a page reserve less than 12, including 0: the nonce is the first min(reserve, 12) bytes of the reserve, padded with zeros. An open database and an encrypted one with reserve 0 are told apart by the first 16 bytes of the file.
- **FR-013**: The cache MUST find the changed pages also where there is no nonce: in an open database and in a database with reserve 0. A page counts as changed if its bytes changed; when the format or the reserve changes, the cache is rebuilt (FR-009).
- **FR-014**: The `machine-id` key MUST also be tried with the machine id without `{`, `}`, `-` and `/` if the id given by the user (`--machine-id`, `<profile>/machine-id`) contains them; on macOS the id with dashes stays the correct variant.

### Key Entities

- **Database format**: plain SQLite or SQLite SEE; the sign is the header of the first page.
- **Schema version**: a number (or a string) from the `Versions` table; in old versions it can be a Viber version number (`13.9.0.2`).
- **Migration step**: a schema change from one version to the next, as Viber does it.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On a live profile of each supported old version the output of `chats` and `messages` matches what Viber shows, by the number of chats and messages.
- **SC-002**: For each pair of neighboring supported schemas our own migration gives the same history as the migration by Viber itself (0 differences in the history tables), as for 69 -> 83 (014, Assumptions).
- **SC-003**: The documentation names 100% of the supported schemas and migrations.

## Assumptions

- Research (2026-12-23) in a Windows 11 VM: versions 13.9.1.10, 18.8.0.4, 21.6.0.2, 23.9.0.4, 24.5.0, 25.9.0, 26.0.0, 26.8.4, 27.3.0 were installed one after another over one profile; none of them required a new activation or an update. For each one the schema, the file format and test events were recorded; the migration steps were reconstructed from the binaries (Windows 18.8-27.3, Linux 27.3 and 29.7) and described in our own words (outside the repository, `~/viber_restore/old-versions`).
- The encryption of a new Viber 21.6 profile and the key by SID were checked on data 2026-12-23 (a new activation of the account by the owner). The conversion of an open database was checked 2026-12-23 with Viber 27.3 for Windows, started by hand through `UserSettings.SecuredData` = 10 in `config.db` (the value the server flag writes): Viber converted the database to SEE with reserve 0 and works with it. A conversion started by the real server flag was not observed.
- Without access to the update server the old Viber 13.9 downloads and installs 17.5.1.2 by itself; in the VM the update download is blocked in `hosts`.
- Installers of old versions for Linux (deb, rpm, AppImage: 13.3-24.9) and macOS (18.6-24.6) were found; the check on these platforms comes after Windows.
- An old Viber may not let the user into the account or may require an update; such versions are not supported live (Edge Cases).
