# Feature Specification: Viber database schema documentation for `sql` queries

**Feature Branch**: `014-schema-docs`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-24); two checks are open (tasks T023, T024)

**Input**: User description: "Add to the project separate documentation on the database schemas, constants and typical queries - it will be useful for agents to solve specific tasks through sql."

## Clarifications

### Session 2026-12-22

- Q: Why separate documentation? -> A: viberdb commands cover frequent tasks; rare ones (own statistics, special selections, data checks) the agent solves with a `sql` query (001, FR-016) to the cache or to the backup history, and for this it needs the schema, the constants and ready query samples (owner decision 2026-12-22).
- Q: Can SQL be taken from the Viber binary? -> A: no: the documentation and the code get only a description in our own words (tables, columns, schema mapping, codes) and our own queries; the research of the binary is kept outside the repository (FR-010).
- Q: Should agents get common views on top of the schemas? -> A: no: agents can do the analysis with a known schema, and all query variants cannot be foreseen; the documentation describes the schemas, codes and samples (owner decision 2026-12-22; FR-013).
- Q: In which schema is the backup history? -> A: in the latest available schema (002, FR-026), so query samples for the backup history are written for the newest supported schema, and for the cache - for each supported one.

### Session 2026-12-23

- Q: How many query samples? -> A: only the typical queries, fewer than the 20 planned before: at most 10; agents write the rare queries themselves from the schema (owner decision 2026-12-23; FR-004).
- Q: Which schema versions are supported? -> A: 69 (Viber 27.x), 83 (29.7, Linux) and 85 (29.9.2, Windows); schema 85 has the same tables as 83 (checked on live profiles 2026-12-23; FR-001).
- Q: Was the description of the migration 69 -> 83 checked on data? -> A: yes: the migration was reconstructed from the Viber 29.7 binary, reproduced with our own queries, and on the laptop backup it fully matched Viber's own steps; the documentation gets only the conclusions in our own words (checked on live profiles 2026-12-23; FR-002, FR-010).
- Q: Should old schemas (before 69) and the migrations to them be described? -> A: yes: viberdb also supports old Viber versions, including those with an unencrypted database, and the documentation describes all schemas and all migrations between them (owner decision 2026-12-23; 016, FR-001, FR-002).
- Q: Is code 66 described correctly in the current documentation? -> A: no: 66 is the service message "member added to the group", not a deleted message; it is fixed together with this documentation and the 008 implementation (checked on live profiles 2026-12-23; FR-003, 008 FR-009).
- Q: One page or several? -> A: four pages in both languages: the tables (`schema.md`), the codes (`codes.md`), the samples (`queries.md`), the Viber versions with the old schemas and the transitions (`versions.md`); `viberdb docs schema` prints the four (agent decision 2026-12-23, for the owner to review; Assumptions, plan R1, R2).
- Q: Which word do the group service messages get? -> A: `service`, like 77: 66, and also 67 (several members added) and 69 (a member removed); `deleted` is only 72; 65 stays `type65` (agent decision 2026-12-23 for 67 and 69, for the owner to review; plan R5).
- Q: What does `info` show for the string schema of Viber 13.9? -> A: the string itself, `"schema_version": "13.9.0.2"` (it was read as 13); a number for every schema `N.0.0.0`; `schema_described` is true for the schemas the documentation describes (`13.9.0.2`, 18, 40, 48, 51, 59, 60, 67, 69, 83, 85) (agent decision 2026-12-23, for the owner to review; FR-008, plan R6).
- Q: What is known of the transition 83 -> 85? -> A: only that a profile created by Viber 29.9.2 has the tables of 83; the steps 84 and 85 were not taken from the binary, and the documentation calls them unknown (agent decision 2026-12-23, for the owner to review; FR-002, plan R9).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The agent writes its own query (Priority: P1)

The owner asks the agent for something that viberdb commands do not have (for example, "in which groups do I most often reply within a minute"). The agent reads the schema documentation from `viberdb docs`, learns the schema version of the account from `viberdb info`, takes a close query sample and runs its own query through `viberdb sql`.

**Why this priority**: This is the purpose of `sql`; without the schema and the codes the agent guesses columns and values and makes mistakes.

**Independent Test**: Give an agent without network access only `viberdb docs` and synthetic databases of schemas 69, 83 and 85; set 10 tasks that the commands do not cover; check that the agent's queries give the expected answer on each schema.

**Acceptance Scenarios**:

1. **Given** an installed viberdb without network, **When** the agent runs `viberdb docs schema`, **Then** it gets the description of tables, columns, codes and query samples for each supported schema version.
2. **Given** an account with schema 83, **When** the agent runs `viberdb info --format json`, **Then** it sees the schema version of the account and the Viber version that last wrote to the database.
3. **Given** a query sample from the documentation, **When** the agent runs it through `viberdb sql` on a database of any supported schema, **Then** the query runs without errors and gives the result described in the documentation.

---

### User Story 2 - The meaning of a code (Priority: P2)

The agent or the owner sees `type66` or an unclear flag in the output and finds in the documentation what the code means, on which versions and platforms it was observed and how well this is checked.

**Why this priority**: Unknown codes occur all the time (`typeN` in the output); an honest mark of how well a code is checked protects against wrong conclusions.

**Independent Test**: For each code that viberdb prints as a word, check that the documentation names it, its meaning and the source of the information.

**Acceptance Scenarios**:

1. **Given** a code that viberdb prints as a word (for example, `deleted` for 72), **When** the agent looks for it in the documentation, **Then** it finds the meaning, the schema versions and the source of the information.
2. **Given** a code whose meaning is not known, **When** the agent looks for it, **Then** the documentation calls it unknown and says where it was seen.

---

### User Story 3 - Old history after a schema migration (Priority: P3)

The owner opens a backup whose history was migrated from schema 69 to 83 (002, FR-025) and wants to understand what changed and where the previous history is.

**Why this priority**: It is needed rarely, but without a description of the schema mapping the data of the previous schema cannot be read correctly.

**Independent Test**: Using the documentation, match the rows of a synthetic schema 69 database with the rows of the same history in schema 83.

**Acceptance Scenarios**:

1. **Given** a backup with a schema migration, **When** the owner reads the documentation, **Then** he finds which column of schema 69 matches which column of schema 83 and which data Viber drops during its migration.

---

### Edge Cases

- The schema version is newer than the ones viberdb knows: `info` shows its number with the mark "not described", the documentation says that the queries may not fit.
- A code occurs only on one platform or in one version: this is stated for the code.
- The meaning of a code is taken from the Viber binary and was not observed in data: marked "not checked on data".
- A query sample depends on the schema: a variant is given for each supported schema, or a common variant if it is the same.
- A known fix to the current `docs/{en,ru}/schema.md`: code 66 is described there as "deleted message", but according to the data it is the service message "member added to the group" (008 FR-009); in the same way `Body` of a voice message is clarified - it is an upload id, not a file number (010). The same reading of 66 may also be in the viberdb code; the fixes are made together with this documentation and the 008 implementation.
- viberdb data in the backup history (the whole list of 002 FR-030: deletion marks, message origin, group membership log) is described together with the implementation of these features, not earlier.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The documentation MUST describe each supported schema version of the account database (all schemas that viberdb supports, starting with the schema of the oldest supported Viber version (016 FR-001), including the schemas of unencrypted databases; now described are 69 - Viber 27.x, 83 - Viber 29.7, 85 - Viber 29.9.2 for Windows, with the same tables as 83; old schemas are added based on the results of the 016 research): tables, columns, their meaning and units (time in ms since the UTC epoch, etc.), links between tables; and also `config.db` (accounts).
- **FR-002**: The documentation MUST explain how to find the schema version (the `Versions` table, signs like `Events.MessageType`), and MUST describe each migration between neighboring supported versions, from the oldest to the newest: the mapping of tables and columns and the data that Viber drops during its migration.
- **FR-003**: The documentation MUST list the codes and flags that are needed for queries: event and message types, message statuses, direction, chat flags (group, community, etc.), member roles, call type and outcome, reaction kinds, JSON fields in `Info`. Each code MUST have a meaning, the schema versions where it occurs, and the source of the information: "observed" (version and platform), "from the Viber binary, not checked on data" or "unknown".
- **FR-004**: The documentation MUST contain query samples for the typical tasks only, at most 10: the messages of a chat for a period, who wrote how much, replies to a message, edits and deleted messages, reactions to a message, the files of a message, calls, the members of a group, text search, and the link of a message to its contact and chat with the time in local time. Each sample MUST have the task in one sentence, a query for each supported schema (or a common one) and a description of the result columns.
- **FR-005**: Each query sample MUST be checked by an automatic test on synthetic databases of each supported schema: the query runs through `viberdb sql` without errors and gives the expected result.
- **FR-006**: Each code that viberdb prints as a word or uses in its queries MUST be in the documentation; this MUST be checked by an automatic test (like the test that the documentation names each command).
- **FR-007**: The documentation MUST be available without network from the binary: `viberdb docs schema` prints it in full, `viberdb docs --full` includes it, the MCP tool `docs` returns it in the same way (011 FR-022); it MUST be on the site and in `llms-full.txt`, in English and Russian (`docs/{en,ru}/`).
- **FR-008**: `info` MUST show for each account, in addition to the 001 fields (FR-012, `contracts/cli.md` of feature 001), the field `schema_version` - the schema version of the database (the last record of the `Versions` table) and the field `viber_version` - the Viber version that last wrote to the database (`Settings.ViberVersion`); for a schema version that is not in the documentation - the mark "not described". With `--backup` the values are taken from the backup manifest (002 FR-031).
- **FR-009**: Sample values in the documentation MUST be synthetic: no real names, phones, texts or tokens (constitution, II).
- **FR-010**: The documentation and the code MUST NOT contain SQL copied from the Viber binary: the schema mapping and the codes are described in our own words, the queries are written anew.
- **FR-011**: The documentation MUST describe what `sql` applies to: the account cache, the backup history (`--backup`), a decrypted backup (`--plain`); that `sql` only reads (001, FR-017); and how to open the backup history with any SQLite program.
- **FR-012**: The documentation MUST describe all viberdb data in the backup history by the list of 002 FR-030 (deletion marks `ViberdbDeleted`, message origin, group membership log) together with the implementation of these features.
- **FR-013**: viberdb MUST NOT provide common views on top of the schemas: agents write queries to the Viber tables using the documentation (owner decision 2026-12-22).

### Key Entities

- **Schema version**: the number from the `Versions` table of the account database (69, 83, 85, ...); it defines the tables and columns.
- **Code**: a numeric or string value of a column or a JSON field with a meaning, versions and a source of information.
- **Query sample**: a task, a query for each schema, a description of the result, a test.
- **Schema mapping**: which column of one schema version matches which column of another, and what is lost in the Viber migration.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: An agent that has only `viberdb docs` and `viberdb sql` solves at least 8 of 10 control tasks that viberdb commands do not cover, with a correct answer on each supported schema.
- **SC-002**: 100% of query samples pass the tests on synthetic databases of all supported schemas.
- **SC-003**: 100% of codes that viberdb prints as a word are in the documentation with the source of information.
- **SC-004**: The documentation has no real name, phone, text or token (checked against a list from the owner's profile on his machine, without publishing the list).

## Assumptions

- Sources of information: observations on the owner's profiles (Linux 27.3 and 29.7, macOS and Windows 29.9.2), the research of the Viber binary (`~/viber_restore`, outside the repository) and the Viber protocol; only the conclusions go into the repository.
- Now part of the information is in `docs/{en,ru}/schema.md`; this feature extends it and, if the document gets large, splits it into several pages (schema, codes, queries).
- Viber on the owner's laptop migrated from schema 69 to 83 on 2026-12-21, and the decrypted laptop backup from 2026-10-25 is still in schema 69: on this pair on 2026-12-23 the description of the migration 69 -> 83 was checked, reconstructed from the Viber 29.7 binary and reproduced with our own queries: our own migration matched the step-by-step application of the Viber steps, and with the database migrated by Viber only the data that changed later differs (including after the community cleanup, 002 Assumptions). What Viber loses during the migration is listed in 002 (Assumptions); the documentation retells it in our own words (FR-010).
- Schema 85 (Viber 29.9.2, Windows, the profile was created directly in it) has the same tables as 83 (checked 2026-12-23); column differences between 83 and 85, if found, are described by FR-002.
- Synthetic databases for the tests are created by viberdb code (as in 001, T005) for each supported schema.
