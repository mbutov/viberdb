# Contract: command line

Changes of the `watch` and `events` interface. The other commands do not change, except for the
`deleted` field in `info.sync_report` (the number of deletions written by the sync of this run).

## Events

- `message`, `edited`, `reaction` - as before; `edited` also for a call record that Viber changed
  after the call (29.x, code 80): the current call record with `edit_of` = its `token` (FR-012).
- `deleted`: `event`, `cursor`, `time`, `ts` (when noticed), `chat_id`, `chat`, `type` = `deleted`,
  `token`, `deleted_for` (`everyone` or `me`); there is no text.

## Cursor

- Form: `EVENT.REACTION.DELETION`, three non-negative integers separated by dots, for example `141146.1908.12`.
- A cursor of another form (`141146.1908`, `141146`, `x`) in `events --after` and `watch --since` - exit code 1:
  `viberdb: bad cursor '<text>': a cursor is EVENT.REACTION.DELETION, three numbers from events or watch`.
- A cursor ahead of the history - a warning
  `viberdb: the cursor is ahead of the history (<parts>): another account or an older database; going on from the current end`,
  events from the current end, exit code 0.
- The deletion position of the cursor is older than the kept records - a warning
  `viberdb: deletions before <time> are no longer kept (30 days, 100000 records); earlier ones are missed`.
- A gap mark after the cursor - a warning
  `viberdb: the cache was built anew at <time>: deletions before it may be missed`.

## `watch`

```text
viberdb watch [--chat CHAT]... [--reactions] [--since CURSOR|AGE|TIME] [--interval SECONDS]
```

- `--interval`: 0.2-60, 2 by default; out of range - exit code 1
  `viberdb: --interval must be between 0.2 and 60 seconds`.
- Events: `message`, `edited`, `reaction` (with `--reactions`), `deleted`; one per line.
- stderr: `viberdb: building the cache of the account (once)` before the first cache build;
  `viberdb: watching from cursor <cursor>; Ctrl+C stops`; cursor and gap warnings;
  `viberdb: <reason>; events lag behind (cache of <time>)` - once per lag longer than 30 s,
  then `viberdb: caught up`; `viberdb: <error> (trying again)` - once per series of errors.
- Stopping: Ctrl+C; closed stdout - exit code 0; cache directory removed - exit code 1
  `viberdb: the cache <path> was removed (uninstall?); stopping` (the same for `events --wait`).
- `--plain` - exit code 1: `viberdb: watch follows a Viber profile; a plain copy does not change (events --after reads it)`.

## `events`

```text
viberdb events [--after CURSOR] [--chat CHAT]... [--reactions] [--limit N] [--wait SECONDS] [--interval SECONDS]
```

- Without `--after`: only the current cursor.
- `--after`: the events after the cursor, including deletions from the journal; the last line is the cursor
  (`{"event":"cursor","cursor":"E.R.D"}`; in TSV - `cursor E.R.D` in stderr).
- `--limit N`: no more than N events; the cursor is after the last printed one.
- `--wait SECONDS`: 0-120 (0 by default; out of range - exit code 1); if there is nothing after the cursor,
  wait up to SECONDS seconds for the first event, checking the files once per `--interval`; with no events in time -
  only the cursor. With `--plain` it does not wait.
- `--plain`: events from the copy, without deletions; the deletion part of the cursor stays the same.

## TSV

Events of `watch` and `events` in TSV have fixed columns: `event`, `cursor`, the columns of the
message record, `edit_of`, `deleted_for`.
