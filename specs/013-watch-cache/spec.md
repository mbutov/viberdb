# Feature Specification: Watching over the cache

**Feature Branch**: `013-watch-cache`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-23)

**Input**: User description: "`watch` and `events` work over the cache from 001, synced page by page, without a separate image in memory: after the live files change, the cache is synced (only the changed pages are written), then new messages, edits, reactions and deletions are reported. Requirements: latency (an event within 5 s), disk writes in proportion to the changed pages, several watchers at once (one sync per change, no interference), idle CPU while waiting, behavior on a burst of messages (debounce and rate limit, a configurable interval), deletions visible in `events` too if possible, cursor validity."

## Clarifications

### Session 2026-12-22

- Q: Should the cache keep a deletion journal for `events`? -> A: yes, without text: time, chat, `token`, `deleted_for` and the position in the journal (as in Key Entities and data-model 001; clarified 2026-12-23; FR-014).
- Q: How is the cursor written? -> A: as the text `EVENT.REACTION.DELETION` - three integers separated by dots (agreed 2026-12-22; FR-015); a cursor of another form gives exit code 1 with an explanation (owner decision 2026-12-22).
- Q: How does `events` wait for new events for the MCP tool? -> A: with the command-line parameter `events --wait SECONDS` (up to 120 s); the `events` tool (011) uses it; paged output exists only in the MCP tools (agreed 2026-12-22; FR-021).
- Q: What to do when the deletion journal is full? -> A: the oldest records go; `events` with a cursor older than the oldest kept record warns in stderr (agreed 2026-12-22; FR-022).
- Q: How to report a change of a call record? -> A: with an `edited` event with `edit_of` = the call `token` (009, User Story 4) (agreed 2026-12-22; FR-012).
- Q: Does viberdb keep the cursors of watchers? -> A: no: the caller passes the cursor - the agent, or the MCP server in reply to a call from the agent (011 FR-016) (agreed 2026-12-22; FR-023).

### Session 2026-12-23

- Q: Should a `deleted` event be given when Viber cleans up communities? -> A: no: a message that disappears and is older than the oldest event left in the community is not a deletion (owner decision 2026-12-23; FR-025, 002 FR-033).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - New things in Viber as they are written (Priority: P1)

The owner asked an agent to watch Viber. The agent starts `watch` and gets new messages, edits, reactions and deletions a few seconds after Viber writes them. At the same time the owner's machine does not wear out the disk and is not loaded while idle.

**Why this priority**: This is the main purpose of watching. Now each database change costs a new decrypted copy; with the cache from 001 it costs only the changed pages.

**Independent Test**: Start `viberdb watch --format json`, send a message to the account from a phone, edit it, add a reaction and delete it; measure the latency of each event and the amount viberdb wrote to disk.

**Acceptance Scenarios**:

1. **Given** Viber and `watch` are running, **When** a new message arrives, **Then** `watch` prints a `message` event no later than 5 s after Viber writes it.
2. **Given** `watch` is running, **When** the sender edits a message, **Then** `watch` prints an `edited` event with the new text and `edit_of`.
3. **Given** `watch --reactions`, **When** someone adds a reaction, **Then** `watch` prints a `reaction` event.
4. **Given** `watch` is running, **When** a message is deleted for everyone or only for me, **Then** `watch` prints a `deleted` event with `deleted_for` = `everyone` or `me`.
5. **Given** `watch` is running and Viber writes nothing new for an hour, **When** the hour has passed, **Then** viberdb wrote nothing to disk and printed nothing during this hour.

---

### User Story 2 - Several watchers at once (Priority: P2)

Several agents or sessions watch one account at the same time (`watch`, periodic `events`, the MCP server from 011). Each database change is synced into the cache once, and each watcher gets its own events independently of the others.

**Why this priority**: The owner runs several sessions at the same time. Without a shared sync each of them would decrypt and write the same pages.

**Independent Test**: Start three `watch` (two with different `--chat`) and `events` every 10 s; send 20 messages; compare the events of each watcher with the expected ones and count the cache syncs.

**Acceptance Scenarios**:

1. **Given** three `watch` of one account, **When** one message arrives, **Then** the cache is synced once, and each `watch` prints the event exactly once.
2. **Given** two `watch`, **When** one of them is stopped during a sync, **Then** the other goes on without errors, and the next sync brings the cache up to the live database.
3. **Given** `watch` is running, **When** another process runs `messages` or `events`, **Then** it gets a consistent result and waits no longer than one sync.

---

### User Story 3 - A burst of messages (Priority: P2)

After a long time offline, Viber gets hundreds of messages within a few seconds or minutes and writes to the database without a break. `watch` prints all events in order, without gaps or repeats, and does not sync the cache on every Viber write.

**Why this priority**: Such a burst happens each time the machine is turned on after a weekend. It shows the latency, the disk wear and the load.

**Independent Test**: Replace the live database with a synthetic source that appends 1000 messages in 60 s; check that `watch` printed all 1000 in order and the number of syncs did not exceed 60 / interval + 1.

**Acceptance Scenarios**:

1. **Given** `watch` is running, **When** Viber writes without a break, **Then** the cache is synced no more often than once per interval, and events come out no less often than once per interval plus 3 s.
2. **Given** the burst is over, **When** an interval passes, **Then** all events of the burst have been printed in cursor order, without repeats.
3. **Given** `watch --interval 10`, **When** Viber writes without a break, **Then** the cache is synced no more often than once in 10 s.

---

### User Story 4 - Deletions by cursor (Priority: P3)

An agent that looks into the history from time to time with `events --after` learns about deleted messages too, not only about new messages, edits and reactions.

**Why this priority**: Now only a running `watch` sees deletions. An agent that does not keep a process running needs them less often than new messages.

**Independent Test**: Take an `events` cursor, delete one message for me and another one for everyone, call `events --after` with the cursor.

**Acceptance Scenarios**:

1. **Given** the cursor of a past `events`, **When** a message was deleted for everyone after it, **Then** `events --after` prints a `deleted` event with `deleted_for` = `everyone`.
2. **Given** the cursor of a past `events`, **When** a message was deleted for me after it, **Then** `events --after` prints a `deleted` event with `deleted_for` = `me`.
3. **Given** a `deleted` event, **When** the agent reads it, **Then** it has only the time, the chat, `token` and `deleted_for`, without the text of the deleted message.

---

### Edge Cases

- Viber moves the WAL journal into the database (checkpoint) without new data: there are no events, the cache pages are not rewritten.
- Viber rewrites the WAL journal from the start without changing its size: the change is noticed.
- Viber rebuilds the database (VACUUM, schema upgrade): many pages change, the sync rewrites all of them, events and deletions are found correctly.
- During a burst, 5 attempts at a consistent read failed (001): `watch` prints no events from an inconsistent state, tries again after the interval and warns in stderr once if the lag is more than 30 s.
- A message arrived and was deleted for me between two syncs: nothing is reported about it; it arrived and was deleted for everyone: a `message` with the type `deleted` is reported.
- The owner cleared a chat or deleted it: one `deleted` event per message; `events --limit` gives them in parts.
- The cache was created anew (`--refresh`, damage, Viber reinstall): deletions between the last sync and the rebuild cannot be found; `watch` and `events` warn about this once.
- The cursor is ahead of the history (the database was restored from an old copy, the cursor of another account): a warning in stderr, events from the current end of the history, the new cursor is the current end.
- The cursor is older than the kept deletions: deletions before the start of keeping are not printed, a warning in stderr.
- `uninstall` while `watch` is running: `watch` stops with a message and does not create the cache again.
- The account files disappeared for a while (Viber recreates the journal or restarts): `watch` waits for them to appear and does not stop.
- The first sync at the start of `watch` creates the cache from scratch (a large database): `watch` says in stderr that it creates the cache, and starts printing events after that.
- `watch --chat`: events of other chats are not printed, but the cursor passes them.
- The reader of `watch` closed its end of the output (the agent stopped): `watch` stops.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `watch` and `events` MUST take data only from the account cache (001); `watch` MUST NOT keep its own copy of the database or its image in memory, and its memory MUST NOT depend on the size of the database and grow over time.
- **FR-002**: `watch` MUST notice a change of the database files or the WAL journal no later than after the interval, sync the cache with the live database (001, FR-013) and then print the events after its cursor.
- **FR-003**: The interval MUST be set with the `--interval` parameter (from 0.2 to 60 s, 2 s by default).
- **FR-004**: While Viber writes without a break, the cache MUST be synced no more often than once per interval, and each event MUST be printed no later than the interval plus 3 s after Viber writes it.
- **FR-005**: `watch` MUST NOT print events from an inconsistent state; if a consistent read failed, `watch` MUST repeat it after the interval and warn in stderr once per lag period longer than 30 s.
- **FR-006**: A sync MUST write to disk only the changed pages and no more than 64 KB of service data; the service data of the cache (including the time of the last sync) MUST be written only if the sync changed the cache pages or the deletion journal. Without a change of the live files, and also if the live files changed without a change of pages (for example, a Viber checkpoint), viberdb MUST NOT write anything to disk, including not updating the modification time of the cache files.
- **FR-007**: If several viberdb processes (`watch`, `events`, other commands, the MCP server) noticed the same change, the cache MUST be synced once; the others MUST wait for the end of this sync and read its result.
- **FR-008**: A cache reader during a sync by another process MUST see a consistent state: before the sync or after it; a process stopped in the middle of a sync MUST NOT interfere with other processes and with the next sync.
- **FR-009**: Between syncs `watch` MUST NOT interfere with other processes that sync and read the cache.
- **FR-010**: While waiting, `watch` MUST only check the state of the files no more often than once per interval and use on average less than 0.1% of one core.
- **FR-011**: Each watcher MUST get each event exactly once, in cursor order, without gaps between syncs.
- **FR-012**: Events MUST be of these kinds and with these fields: `message`, `edited` (with `edit_of`, 005 FR-021), `reaction` (with `--reactions`), `deleted` (`deleted_for`: `everyone` or `me`; time, chat, `token`, no text). A change of a call record after it appears (outcome, duration; 009) MUST be reported with an `edited` event with `edit_of` = the call `token`.
- **FR-013**: viberdb MUST notice the deletion of any message of the watched chats, no matter how old it is, at every cache sync, whoever runs it.
- **FR-014**: `events --after` MUST print the deletions noticed after the cursor. For this the cache keeps a deletion journal: the time when the deletion was noticed, the chat, the `token` of the deleted message, `deleted_for` (`everyone` or `me`) and the position of the record in the journal (the third part of the cursor, FR-015), without text.
- **FR-015**: The cursor MUST be written as the text `EVENT.REACTION.DELETION`: three non-negative integers separated by dots - the last `EventID`, the last `ReactionID` (0 if the schema has no reactions table) and the position in the deletion journal. A cursor of another form MUST give exit code 1 with an explanation.
- **FR-016**: A cursor of a wrong form MUST give exit code 1 with a message; a cursor ahead of the history MUST give a warning and events from the current end of the history.
- **FR-017**: `watch` MUST stop on Ctrl+C, when stdout is closed and after `uninstall`, and MUST NOT leave processes behind; `watch` and `events` MUST NOT start background processes.
- **FR-018**: If the cache was created anew, `watch` and `events` MUST warn once that deletions from the time before the rebuild could be missed.
- **FR-019**: `watch` MUST accept `--since`, `--chat`, `--reactions`, and `events` - `--chat`, `--reactions`, `--limit`; their meaning is described in the command documentation.
- **FR-020**: The documentation (`docs/en`, `docs/ru`, `llms.txt`) MUST describe the latency, the interval, how watchers work together, deletions in `events`, the cursor form and `events --wait`.
- **FR-021**: `events --wait SECONDS` (from 0 to 120, 0 by default) MUST, if there is nothing after the cursor, wait for a new event up to `SECONDS` seconds and print it as soon as it is synced into the cache; the waiting follows the same requirements as `watch` (interval, FR-010); if nothing arrived in time, only the cursor is printed. With `--plain`, `events --wait` MUST return at once, without waiting (the copy does not change): the events after the cursor are printed if there are any, otherwise only the cursor. The MCP tool `events` uses this parameter (011, FR-014); the command has no paged output - it exists only in the MCP tools (011, FR-004).
- **FR-022**: The deletion journal MUST keep no more than 100 000 records and none older than 30 days; when this is exceeded, the oldest records MUST be removed. `events` with a cursor whose deletion position is older than the oldest kept record MUST print the kept deletions and warn in stderr that earlier deletions are missed.
- **FR-023**: viberdb MUST NOT keep the cursors of watchers: the caller passes the `events` cursor (the agent, or the MCP server on a call from the agent, 011 FR-016), `watch` keeps its cursor in memory.
- **FR-024**: `watch` and `events` with `--backup` and `--plain` MUST follow the exceptions of 002 FR-004: with `--backup` both stop with exit code 1 and an explanation; with `--plain` `watch` stops with exit code 1, `events --after` works on the copy without deletions, and `events --wait` returns at once (FR-021).
- **FR-025**: The disappearance of a community message that is older than the oldest event left in this community (not counting pinned ones) MUST NOT give a `deleted` event or a record in the deletion journal: this is a Viber cleanup (002, FR-033).

### Key Entities

- **Watcher**: a `watch` process, an `events` call or the MCP server that prints the events after its cursor; each has its own cursor, the cache is shared.
- **Cursor**: a position in the account history, the text `EVENT.REACTION.DELETION`: the last `EventID`, the last `ReactionID` and the position in the deletion journal; the caller keeps it, not viberdb.
- **Event**: a message record with the fields `event` and `cursor` in front; kinds `message`, `edited`, `reaction`, `deleted`.
- **Sync**: bringing the cache to a consistent state of the live database (001); one per change, shared by all watchers.
- **Deletion journal**: the account deletions noticed during syncs (time, chat, `token`, for whom deleted, position), without text; kept in the cache.
- **Interval**: the smallest gap between two file checks and between two syncs of one watcher.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With the default interval, 95% of events are printed no later than 5 s after Viber writes them, all of them no later than 10 s, including during a burst.
- **SC-002**: The amount viberdb writes to disk per sync is no more than the total size of the changed pages plus 64 KB; for an hour of chatting (at least 100 messages) with five watchers the disk writes are the same as with one.
- **SC-003**: For an hour without changes of the live files, `watch` writes 0 bytes to disk and uses on average less than 0.1% of one core.
- **SC-004**: Five watchers of one account: for each database change the cache is synced exactly once, and each watcher prints each event exactly once.
- **SC-005**: The memory of `watch` on a 100 MB database is no more than 50 MB and does not grow over 24 hours of work.
- **SC-006**: A burst of 1000 messages in 60 s: all 1000 events are printed in order, without repeats; no more than 60 / interval + 1 syncs.
- **SC-007**: Deletions for everyone and for me are printed by `watch` within 5 s and by `events --after` on the first call after the deletion.
- **SC-008**: In 100 trials where a watcher is stopped in the middle of a sync, the cache stays consistent, and the other watchers go on without errors.

## Assumptions

- The feature relies on 001: the account cache, page-by-page sync, 5 attempts at a consistent read; `watch` does not make a new decrypted copy on each change and does not keep the last messages in memory for comparison (FR-001).
- The way to notice file changes (polling the state or system notifications) is chosen in the plan; its requirements are FR-002, FR-010, SC-003.
- The debounce for a burst is built into the interval, there is no separate parameter (principle X).
- The deletion journal keeps records for 30 days and no more than 100 000 records (FR-022); it has no text; `uninstall` removes it together with the cache; it is written only when a deletion is noticed.
- The text of a deleted message disappears from the cache too after the sync: viberdb does not keep what was deleted.
- The cursor is not tied to an account: the agent passes it with the same `--account`.
- With `--plain`, `watch` stops with exit code 1 and an explanation that the decrypted copy does not change and `events --after` reads it; `events --after` works on the copy without deletions.
- The MCP server (011) gets events the same way (`events --wait`) and follows the same sync requirements; it does not keep the cursor, the agent passes it.
- Viber 29.x cleans up communities at each start (found in the 29.7 binary and seen on the laptop data 2026-12-23): in each community only the last 100 events stay (except pins and messages not yet sent), older ones are deleted, then contacts not from the address book that have no events left are deleted. Such disappearances are not counted as deletions (FR-025, 002 FR-033).
- From the implementation of 001 (2026-12-23): the sync writes the cache pages through its own file descriptor, and closing any file descriptor releases all POSIX locks of the process on this file. So a process does not sync the cache while it has an open SQLite connection to the cache: first the sync, then the connection; `watch` and the MCP server close the connection before the next sync and open the cache again after it (after a rebuild it is another file).
