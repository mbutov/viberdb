# Data Model: Watching over the cache

## Account cache (Cache, from 001)

- No format changes: `<cache>/<phone>.db`, `.db.json`, `.lock`.
- The sync report (`SyncReport`, the `sync_report` field in `info`) gets `deleted` - how many
  deletions this sync wrote to the journal.
- The metadata and the pages are written only when pages change (001); the journal - only when a
  deletion is noticed or on a rebuild.

## Deletion journal (Deletion journal)

- File: `<cache>/<phone>.deleted.db` (0600), SQLite with a normal rollback journal; created by the
  first record, removed by `uninstall` together with the cache directory.
- Table `deleted`:

| Column | Type | Meaning |
| --- | --- | --- |
| `pos` | INTEGER PRIMARY KEY AUTOINCREMENT | position, the third part of the cursor; does not repeat |
| `noticed` | INTEGER | when the sync noticed the deletion, ms since the epoch |
| `kind` | TEXT | `everyone`, `me`, `call` (the call record changed) or `gap` (gap: deletions before it could be missed) |
| `chat_id` | INTEGER | chat (NULL for `gap`) |
| `token` | INTEGER | `token` of the deleted message |
| `event_id` | INTEGER | `EventID` of the message (so as not to report what the watcher did not see; for `call` - to take the call record from the cache) |

- There is no text. Limits (FR-022): at each write, records older than 30 days and all but the last
  100 000 by `pos` are removed. The last given position is `sqlite_sequence` (it does not go down
  after old records are removed).
- States:

```text
no file -> first cache build -> gap record (pos 1)
the sync noticed deletions or changed calls -> everyone/me/call records (+ cutting to the limits)
rebuild: old cache usable -> comparison, everyone/me records
rebuild: no old cache / interrupted sync / comparison error -> gap record
uninstall -> no file
```

## Cursor (Cursor)

- `EVENT.REACTION.DELETION`: the last `EventID`, the last `ReactionID` (0 without the `Reactions`
  table), the last position of the deletion journal.
- Current end: `max(EventID)`, `max(ReactionID)`, `sqlite_sequence` of the journal (0 without a journal).
- The caller keeps it; `watch` - in memory.

## Event (Event record)

- A message record with `event` and `cursor` in front: `message`, `edited` (`edit_of`), `reaction`.
- `deleted`: `event`, `cursor`, `time`, `ts` (when noticed), `chat_id`, `chat`, `type` =
  `deleted`, `token`, `deleted_for` (`everyone`, `me`).
- The `events` cursor line: `{"event": "cursor", "cursor": "E.R.D"}` (in TSV - in stderr).

## Sync candidates (internal, not stored)

- Row numbers of table leaf pages from the old versions of changed, cut off and freed pages; the
  "before" message rows by them (`EventID`, code, chat, `token`, time, edit flag); they live only
  during one sync.
