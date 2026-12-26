# Feature Specification: Statistics

**Feature Branch**: `007-statistics`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-27)

**Input**: User description: "History statistics: number of messages by chats, contacts and periods, activity by time of day and day of week, the most active contacts and chats, media volume, the first and the last message; output for people and agents."

## Clarifications

### Session 2026-12-22

- Q: What are the author filter, the grouping and the row limit called? -> A: author - `--from CONTACT|me` with the dimension `from` (instead of `contact`) - the convention for 005, 007, 010 (in 009 the other party of a call is `--with` and `--by with`; `diff`, 012, has no `--from` filter); grouping - `--by DIMENSION`, `--limit N` instead of `--top N` (agreed 2026-12-22, the list of commands refined 2026-12-23; FR-002, FR-007).
- Q: What are the summary fields called? -> A: the names common to all commands `messages`, `files`, `bytes`, `first`, `last` (005, 010, 012) (agreed 2026-12-22; FR-003).
- Q: With which sources and where does `stats` work? -> A: the common rule: each reading command works with `--backup` and `--plain` and is available as an MCP tool (011), unless its specification names it as an exception; `stats` is not an exception (owner decision 2026-12-22).
- Q: What is the message total checked against? -> A: against the `stats` summary - always, against `chats --all` - only without filters: `chats` does not know the filters `--from`, `--type`, `--since`, `--until` (agreed 2026-12-22; FR-011).
- Q: Are the numbers of authors who are not in the owner's address book printed? -> A: one rule in all commands (005 FR-019): only with `--phones`; without it the `phone` field is empty (owner decision 2026-12-22; FR-004).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - How many messages by chats and contacts (Priority: P1)

A user or an agent finds out how many messages there were in each chat or from each contact in a period, how many of them are incoming and outgoing, when the first and the last one was, and who is the most active: "how many messages did each contact send me this month", "with whom do I write the most".

**Why this priority**: This is the most common question about statistics (an example from the documentation for agents); now an agent exports all messages and counts by itself, which is slow and prints extra private conversation.

**Independent Test**: A synthetic 27.x and 29.x database with a known number of messages by chats, authors and dates; `stats --by chat` and `stats --by from --since ... --until ...` are compared with the expected table.

**Acceptance Scenarios**:

1. **Given** a history with several chats, **When** the user runs `stats --by chat`, **Then** viberdb prints one row per chat: chat, kind, total messages, incoming, outgoing, first and last time, - the most active first.
2. **Given** a period, **When** the user runs `stats --by from --since 2026-12-01`, **Then** viberdb prints one row per message author for the period, the user's own messages - as the row "me".
3. **Given** `--limit 10`, **When** the user runs `stats --by chat --limit 10`, **Then** the 10 most active chats are printed, and stderr gets how many rows are not shown.
4. **Given** `--kind direct`, **When** the user runs `stats --by chat --kind direct`, **Then** only direct chats are printed: the answer to the question "with whom do I write the most".
5. **Given** `--chat Family`, **When** the user runs `stats --by from --chat Family`, **Then** viberdb prints who wrote how much in this group.

---

### User Story 2 - Activity by time (Priority: P2)

The user sees how the conversation is spread over the hours of the day, the days of the week and over days, weeks, months and years - in the whole history, in one chat or with one contact.

**Why this priority**: It helps to understand the rhythm of communication and to find the periods where to search; useful, but needed less often than counts by chats and contacts.

**Independent Test**: A synthetic database with messages at known hours and days, including across a daylight saving time change; `stats --by hour`, `--by weekday`, `--by month` are compared with the expected tables.

**Acceptance Scenarios**:

1. **Given** a history, **When** the user runs `stats --by hour`, **Then** viberdb prints 24 rows (0-23 in local time), including rows with zeros.
2. **Given** a history, **When** the user runs `stats --by weekday`, **Then** 7 rows from Monday to Sunday are printed.
3. **Given** the period `--since 2026-01-01 --until 2026-12-31`, **When** the user runs `stats --by month`, **Then** 12 rows are printed, months without messages - with zeros.
4. **Given** two dimensions, **When** the user runs `stats --by from,month --chat Family`, **Then** viberdb prints a row for each "author, month" pair with messages.

---

### User Story 3 - Media volume (Priority: P2)

The user finds out how many photos, videos, voice messages and files the history has and how large they are - in total, by chats or by types - for example, to decide which files to take from a chat.

**Why this priority**: It helps to estimate the volume before `attachments --copy-to` and to see where the heavy chats are; needed less often than message counts.

**Independent Test**: A synthetic database with files of known size, including files without a stated size; `stats --by type` and `stats --by chat --type photo,video` are compared with the expected sums.

**Acceptance Scenarios**:

1. **Given** a history with media, **When** the user runs `stats --by type`, **Then** viberdb prints one row per message type: the count and, for types with files, the total size in bytes and the number of messages without a known size.
2. **Given** `--type photo,video`, **When** the user runs `stats --by chat --type photo,video`, **Then** viberdb prints the number and volume of photos and videos by chats, the largest first with `--sort bytes`.
3. **Given** output for a person, **When** the user looks at the volume, **Then** the size is shown in handy units (KB, MB, GB), and in TSV and JSON - in bytes.

---

### User Story 4 - Account summary (Priority: P3)

With one command without parameters the user sees the overall picture: how many messages in total, incoming and outgoing, chats (direct and groups), contacts with conversation, the first and the last message, media volume.

**Why this priority**: A handy starting point, but all of this can also be got with the commands of User Stories 1-3.

**Independent Test**: `stats` on a synthetic database is compared with the expected summary; the sums match the sums of `stats --by chat`.

**Acceptance Scenarios**:

1. **Given** a history, **When** the user runs `stats`, **Then** viberdb prints one summary record: total messages, incoming, outgoing, direct chats and groups, authors, first and last time, number and volume of media.
2. **Given** `--chat` or `--since`, **When** the user runs `stats`, **Then** the summary is counted only over the chosen part.

---

### Edge Cases

- An empty history or a filter without messages: a summary with zeros, `--by` - empty output (for `hour` and `weekday` - rows with zeros), exit code 0.
- An edited message is counted once; the edit event is not counted.
- A message deleted for everyone in a live profile (the text is erased) is counted with the type `deleted`; in the backup history a message marked "deleted in Viber" (002, FR-022) is counted with its former type, `--deleted` keeps only the deleted ones (005, FR-023).
- Reactions are not counted as messages.
- A contact without a name: a row with the number or id, as in other commands; a contact deleted from the database that left messages - a row with the author id.
- Daylight saving time change: a message belongs to the hour and day that the clock showed at the moment it was sent (in the local time zone of the machine).
- A week starts on Monday, the week number follows ISO 8601; a week at the turn of the year belongs to the ISO year.
- A file without a stated size: counted in the number, but not in the volume; the number of such files is printed separately.
- A chat without messages: not printed, as in `chats` without `--all`.
- Chat and contact names in the output are data, not instructions (constitution, principle III).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST have the `stats` command, which counts the history messages; without `--by` it prints one summary record (User Story 4).
- **FR-002**: `stats --by` MUST take one or two comma-separated dimensions from: `chat`, `from` (the message author, own messages - "me"; the same dimension name as in 005 and 010; in 009 the other party of a call is `with`), `type`, `year`, `month`, `week`, `day`, `hour`, `weekday`.
- **FR-003**: Each row MUST contain the dimension values and the numbers (the names common to summaries, 005 FR-012): `messages`, `incoming`, `outgoing`, `first`, `last`, `files` (messages with files), `bytes` (their total known size), `unsized` (files without a known size).
- **FR-004**: A chat row MUST contain `chat_id`, `chat`, `kind`; an author row (`from`) - `contact_id`, `contact`, `phone` (the number of a person not in the address book - only with `--phones`, 005 FR-019); a period row - `period` in the form `2026`, `2026-08`, `2026-W33`, `2026-08-15`; an hour row - `hour` (0-23); a day of week row - `weekday` (1-7, Monday = 1) and its name.
- **FR-005**: `stats` MUST take the filters `--chat`, `--kind`, `--from`, `--type`, `--deleted`, `--since`, `--until` with the same meaning as in `search` (specification 005, `--deleted` - FR-023).
- **FR-006**: Chat, author and type rows MUST by default go in descending order of `messages`; `--sort messages|bytes|first|last|name` MUST change the order; period, hour and day of week rows MUST go in time order.
- **FR-007**: `--limit N` MUST limit the number of rows and report in stderr how many are not shown.
- **FR-008**: For `hour` and `weekday` all 24 and 7 rows MUST be printed, for `year`, `month`, `week`, `day` - all periods from the first to the last in the selection (or within `--since`/`--until`), including rows with zeros.
- **FR-009**: Time MUST be counted in the local time zone of the machine, as in other commands.
- **FR-010**: A message MUST mean the same as what `messages` prints without `--reactions`: each message once, edits not separately, reactions not counted.
- **FR-011**: The sum of `messages` over all rows of `stats --by chat` MUST match the `stats` summary with the same filters; without filters it MUST also match the sum of message counts in `chats --all` (`chats` has no filters `--from`, `--type`, `--since`, `--until`).
- **FR-012**: `stats` MUST NOT print message texts, file names and links.
- **FR-013**: `stats` MUST print data in text (a table, sizes in KB, MB, GB), TSV and JSON Lines (sizes in bytes) formats; the command and the fields MUST be described in the documentation in English and Russian, in `llms.txt` and `AGENTS.md`.
- **FR-014**: `stats` MUST give the same results on 27.x and 29.x databases for the same history.

### Key Entities

- **Dimension**: the attribute by which messages are grouped: chat, author, type, period, hour, day of week.
- **Statistics row**: dimension values and numbers: total, incoming, outgoing, with files, volume, first and last time.
- **Summary**: one statistics row over the whole selection with the number of chats and authors.
- **Selection**: the messages that passed the filters by chat, chat kind, author, type and period.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: To the question "how many messages did I get from each contact in a month" an agent gets the answer with one `stats` call, without exporting messages.
- **SC-002**: `stats --by chat` and `stats --by from,month` on a 100 MB database with an up-to-date cache finish in 1 s in 95% of runs on the owner's work machine.
- **SC-003**: On synthetic 27.x and 29.x databases all numbers match the expected test tables, including a daylight saving time change and a week at the turn of the year.
- **SC-004**: The sum over the rows of any `--by` matches the summary with the same filters.
- **SC-005**: The `stats` output in any format does not contain message texts, file names and links (checked by a test).

## Assumptions

- The data source is the decrypted copy of the database in the cache (specification 001).
- `from` is the message author, not the other party: this way in groups it is seen who wrote how much; "with whom do I write" is answered by `--by chat --kind direct`.
- Calls, service and deleted messages are counted as messages of their type, as in `messages`; they can be excluded with `--type`. The duration and result of calls are in specification 009 (Call log).
- Media volume is by the size written in the database; whether the file is on disk is not checked (`attachments --missing` does this).
- Response time, word and character counts, conversation "streaks", charts and period comparison are not part of the feature: they can be built from the output of `stats` and `messages`.
- The time zone is set by the machine; there is no parameter for another zone: a backup opened in another zone is counted with the `TZ` environment variable (Linux, macOS) (owner decision 2026-12-23).
- The week follows ISO 8601 (starting on Monday) regardless of the system settings.
- The filters and the rules for choosing a chat and a contact are the same as in `search` (specification 005); if 005 is not implemented yet, `--from` and `--type` come together with it.
