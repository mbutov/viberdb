# Research: Watching over the cache

Decisions of phase 0 of the plan (2026-12-23). The owner assigned the implementation without his
participation; the decisions were made from the specification, 001 and common sense and are written
down here.

## R1. How the sync notices deletions

- Decision: the cache sync itself notices deletions (FR-013) by comparing rows before and after the
  write, but only the rows that could have changed:
  1. Candidates are row numbers (rowid) from the cells of table leaf pages (page type 13) in the
     **old** versions of cache pages: changed ones (their nonce is different), ones cut off at the
     end and freed ones. A freed page is a number in the list of free pages (trunk pages from the
     new header, bytes 32-35), if the trunk page itself changed: SQLite does not rewrite a page when
     it frees it (without `secure_delete`), so its nonce is the same, but the rows on it are gone.
  2. Before the pages are written - a query to the old cache: message rows of `Events` (in 27.x -
     `Events` of type 0 with `Messages`) whose `rowid` is in the candidates (in 27.x - also
     `Messages.rowid`): `EventID`, message code, chat, `token`, time, edit flag.
  3. After the write - the same `EventID` in the new cache. No row (or it has a different `token`) -
     deleted for me (`me`); the code became 72 - deleted for everyone (`everyone`). An edit row
     (`Info.edit`) does not count as a message: its disappearance is not a deletion.
  Row numbers of other tables get into the candidates too (they have their own rowid), but this is
  harmless: such `Events` rows do not change, and the comparison gives nothing.
- Rationale: a deletion in Viber is the disappearance of an `Events` row (for me) or its replacement
  with code 72 (for everyone; in 27.x - `Messages.Type`), so it is always a change of the table leaf
  page where the row was. Row numbers are read from the page cells without parsing the records
  (record length, rowid - two varints), so the method does not depend on the column order of schema
  69, 83 or 85. The cost is in proportion to the changed pages: after one message - 1-3 pages, a few
  hundred candidates and two queries by `rowid`/`EventID` (primary key).
- Alternatives considered: keep the last messages in memory and compare copies (this is how it was:
  it breaks FR-001 and does not see deletions of old messages and deletions synced by another
  process); compare the whole `Events` table at each sync (hundreds of ms on a large database for
  each change); parse `Events` records right from the pages (depends on the column order, record
  overflow); `dbstat`/`sqlite_dbpage` - they are not in the `rusqlite` build.

## R2. Cache rebuild

- Decision: if the cache is rebuilt and the old cache is usable (same format, the sync was not
  interrupted: too many changed pages, a different page layout, `--refresh`), the new file is
  compared with the old one in full before the replacement: both message selections by `EventID`,
  by merging, without loading into memory. If there is no old cache or it is not usable (first sync,
  interrupted sync, damage) or the comparison failed, a gap mark (`gap`) is written to the journal:
  deletions before it could be missed (FR-018). The journal is not cleared on a rebuild: its
  positions stay correct.
- Rationale: VACUUM and a Viber schema upgrade change almost all pages; while the changes are less
  than 64 MiB, this is a normal sync (R1 with candidates from all pages), and above that it is a
  rebuild, and the full comparison keeps the deletions (edge case "Viber rebuilds the database"). A
  rebuild is rare, a full comparison takes seconds on a large database.
- Alternatives considered: always only a gap mark (loses deletions on a VACUUM of a large database);
  clear the journal on a rebuild (the cursors of watchers would become "ahead").

## R3. Deletion journal

- Decision: a separate SQLite file `<cache>/<phone>.deleted.db` (0600) next to the cache, in the
  normal rollback journal mode (without `-wal`/`-shm`):
  `deleted(pos INTEGER PRIMARY KEY AUTOINCREMENT, noticed, kind, chat_id, token, event_id)`.
  `kind`: `everyone`, `me` or `gap`. Only the sync writes it, under the account lock, in one
  transaction: new records, then removal of records older than 30 days and of all but the last
  100 000. The file is created by the first record (the gap mark of the first cache build); readers
  open it without creating it. `uninstall` removes it together with the cache directory; `--refresh`
  does not touch it.
- Rationale: the cache is a page-by-page copy of `viber.db`, it cannot have its own tables; SQLite is
  already there, it gives an atomic write, a consistent read by other processes and numbers that do
  not repeat after old records are removed (`AUTOINCREMENT`, `sqlite_sequence`). Writing several
  deletions is 1-3 journal pages and the same in the rollback file: less than 64 KB of service data
  (FR-006); on a mass deletion (clearing a chat) the amount grows in proportion to what was deleted,
  as does the number of changed pages of the database itself.
- Alternatives considered: JSON lines in one file (cutting to 100 000 records means rewriting the
  whole file, more than 64 KB); a table in the `.db.json` metadata (rewritten in full at each sync).

## R4. Write order during a sync

- Decision: page-by-page sync: candidates and "before" rows (R1) - before the pages are written;
  then, as in 001, `syncing` in the metadata, the pages, `COMMIT`; then the "after" rows, the
  community cleanup (R6), the write to the journal; then the metadata without `syncing`. Rebuild: the
  comparison (R2) before the file replacement, the write to the journal - after a successful
  replacement. An error while finding deletions does not break the sync: a gap mark is written to
  the journal.
- Rationale: a process killed between writing the pages and the journal leaves `syncing`; the next
  sync rebuilds the cache without the old one (R2) and writes a gap mark - watchers get a warning,
  not a silent loss. If the cache was not replaced (Windows, the cache is open), the journal does
  not change.

## R5. Cursor

- Decision: `EVENT.REACTION.DELETION` - three non-negative integers separated by dots (FR-015); a
  cursor of one or two numbers (as in early 0.7.0 builds) and any other text give exit code 1 with an
  explanation that the cursor comes from `events` or `watch` of this version. A cursor "ahead" (a
  part is greater than the current end: another account, the database was restored from an old copy,
  the journal was removed) - a warning, this part is set to the current end, events are printed from
  it (FR-016). If the deletion position of the cursor is below the first kept journal record (and the
  journal has given out more than the cursor had) - a warning that earlier deletions are missed
  (FR-022). Without a journal (`--plain`) the deletion part of the cursor stays as it is.
- Rationale: each part is a number of its own sequence, which only grows; checking part by part
  does not lose messages when only the journal is gone.

## R6. Community cleanup (FR-025)

- Decision: a `me` deletion is not written if the chat is a group (the group flag `ChatInfo.Flags`
  bit 4, a name or more than two members, as in `chats`), at least 100 messages are left in it after
  the sync, not counting pins (code 15), and the missing message is older than the oldest of them (by
  time, then by `EventID`). `everyone` deletions (code 72) are always deletions.
- Rationale: no separate community flag was found in the database (014 has not described it yet),
  and Viber 29.x keeps the last 100 events in a community at each start. The condition "at least 100
  left" does not let a chat clearing or a deletion in a small group be taken for a cleanup; the only
  deletion that can be dropped by mistake is a for-me deletion of the oldest message of a group with
  more than 100 messages.
- Alternatives considered: the rule "older than the oldest left" for all groups (clearing a group
  that leaves a service message would give no events); for all chats (the same in private chats
  too).

## R7. Several watchers

- Decision: the shared sync is the account lock from 001: the first one to notice a change syncs the
  cache and writes the journal, the others wait for the lock (FR-007), then see that the live files
  are in the state from the metadata. If the files were changed less than 2 s before that sync (the
  "racy git" rule from 001), they compare the page nonces once more (reading 12 bytes per page), but
  decrypt nothing and write nothing. Between checks `watch` keeps no connections to the cache and
  the journal (FR-009). Cursors are not kept (FR-023).
- Rationale: this way the cache is written once per change with any number of watchers (SC-002,
  SC-004); the repeated nonce check protects against a change within one mtime tick and costs
  almost nothing.

## R8. How to notice file changes, interval

- Decision: polling the size and mtime of `viber.db` and `viber.db-wal` once per interval
  (`--interval`, 0.2-60 s, 2 s by default; out of range - exit code 1). A sync only after a change,
  and no more often than once per interval: after each check the watcher sleeps for the interval.
  The debounce of a burst is not done separately (principle X): when Viber writes without a break,
  the sync runs once per interval and takes everything written.
- Rationale: two `stat` per interval are fractions of a millisecond, less than 0.1% of a core
  (FR-010); file system notifications differ on the three platforms and need dependencies. A WAL
  rewrite from the start without a size change changes the mtime.

## R9. Errors, lag, stopping watch

- Decision:
  - The sync answered with the previous cache (Viber wrote during all five reads, the cache was
    being read, the cache was not replaced): `watch` prints events from this cache (it is
    consistent), does not remember the new state of the files and tries again after the interval; a
    warning - once, when the lag lasts longer than 30 s, and the line "caught up" after it (FR-005).
  - A sync or read error (the account files disappeared, Viber recreates the journal): one message
    in stderr per series of errors, `watch` waits and tries again.
  - The cache directory disappeared (`uninstall`): `watch` and `events --wait` stop with exit code 1
    and a message, the cache is not created again (FR-017).
  - stdout was closed by the reader: on Unix a `poll` check at each interval (POLLERR/POLLHUP), on
    all platforms - a write error; `watch` stops with exit code 0.
  - The first cache build at the start of `watch`: a line in stderr that the cache is being created.
  - A gap mark in the journal after the cursor: one warning per mark (the cursor passes it).
  - `--refresh` of `watch` rebuilds the cache only at the start (before - at each change).
- Rationale: FR-005, FR-017, FR-018 and the edge cases of the specification.

## R10. Events and order

- Decision: the events after the cursor are three sequences in the order of their numbers: messages
  and edits (`EventID`), reactions (`ReactionID`, 29.x) and deletions (journal position), merged by
  time; the cursor of each event covers everything printed before it. `time`/`ts` of a `deleted`
  event is the time when the sync noticed the deletion (this is what the journal has), the fields
  are: `event`, `cursor`, `time`, `ts`, `chat_id`, `chat`, `type` (`deleted`), `token`,
  `deleted_for`. A deletion of a message with an `EventID` greater than the `EVENT` of the cursor is
  not printed: the watcher did not see it (the message arrived and was deleted between two calls; one
  deleted for everyone comes out as a `message` event with the type `deleted`). `--chat` filters
  deletions too; the cursor passes the events of all chats.
- Rationale: FR-011, FR-012, edge case "arrived and was deleted".

## R11. events --wait, --plain and --backup

- Decision: `events --wait SECONDS` (0-120, out of range - exit code 1): if there is nothing after
  the cursor, the command closes the cache and waits like `watch` (polling once per `--interval`, a
  sync after a change), until the first event or the deadline; it prints the events and the cursor.
  With `--plain` - without waiting. `watch --plain` - exit code 1. There is no `--backup` in master
  yet (002 is in progress); 002 will add the exceptions of 002 FR-004 for `--backup` (or this branch
  on a rebase, if 002 is merged earlier).
- Rationale: FR-021, FR-024; the MCP tool `events` (011) calls the same code.

## R12. One process and POSIX locks

- Decision: the rule of 001 extends to the deletion journal: a process does not sync the cache while
  it has an open connection to the cache or the journal; `watch` and `events --wait` close both
  before each sync. Inside the sync, the connections to the old and the new cache are opened and
  closed before and after the pages are written, never during it. Readers open the journal for
  reading and writing (without creating it) to roll back a hot rollback journal if the writing
  process was killed.

## R13. TSV of events

- Decision: events of different kinds in one TSV table are printed with fixed columns (the columns
  of the message record, then `edit_of` and `deleted_for`); JSON Lines and text do not change.
- Rationale: before, the TSV header was taken from the first row, and a `deleted` event after a
  `message` shifted the columns.

## Implementation decisions (2026-12-23)

- R1: `deletions::candidates` collects the candidates from the old cache file before the write; the
  "before" rows - a separate read-only connection, closed before the `BEGIN EXCLUSIVE` of the sync;
  the "after" rows - a new connection after `COMMIT`. In tests without freed pages, 71 of 301
  deletions of a long series were found - the list of free pages is needed.
- A changed call record (FR-012): by the same row comparison. In 29.x a call record (code 80) from
  the old and the new version is compared by `Info`, `Duration` and `Body`; if they differ, a `call`
  record is written to the journal, and `watch` and `events` print an `edited` event with the current
  call record and `edit_of` = its `token`. Whether Viber changes a call record in place is not
  checked (009 User Story 4, "if Viber changes the record"); in 27.x calls are in `Calls` and are not
  printed at all yet (009), so a change is not noticed there. The deletion journal keeps such records
  too - without text, like deletions; they are not counted in `SyncReport.deleted`.
- The `Reactions` table may be missing (the minimal test database): then the reaction part of the
  cursor is 0, and `--reactions` adds nothing (before, `events` failed with "no such table").
- `events` without `--after` prints only the cursor and does not wait, even with `--wait`: there is
  nothing to wait from.
- `--interval` is checked before everything else (also in `events`, even without `--wait`), `--wait` -
  by argument parsing (`clap`, range 0-120).
- Community cleanup: a "group" is found as in `chats` (flag 4, a name or more than two members); the
  count of the rows left and the oldest one - by the message rows of the chat without code 15,
  including service ones.
- A damaged journal (not SQLite): the write to it failed - the file is removed, a new one starts with
  a `gap` mark; cursors with the old position get the "ahead" warning.
- The end of the history and the events after the cursor are read in one read transaction of the
  cache and one of the journal: otherwise a sync by another process between the queries (the last
  `EventID`, then the rows after the cursor) would give a cursor that skips or repeats events. The
  sync waits for the end of such a transaction (5 s).
- The time of `deleted` is the time of the sync, not of the message: this way the events of `watch`
  and `events` go by the time of what happened, and `token` still names the message.
- Not checked on a live Viber (quickstart.md): latency and idle on a real profile, column order and
  presence of `Duration` in schemas 69/83/85 for calls, sync frequency during a burst, `poll`
  behavior on a closed pipe in macOS.
