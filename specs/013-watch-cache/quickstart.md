# Quickstart: checking watching over the cache

## Without Viber (synthetic databases)

1. `cargo test`:
   - `src/deletions.rs`, `src/cache.rs`: a sync of an encrypted database in the 27.x and 29.x
     layouts notices a deletion for me (no row) and for everyone (code 72), including an old
     message and a message from a page that went to the free list; a community cleanup (last 100)
     gives no deletions; the journal is not written without changes; a rebuild compares the old and
     the new cache or writes a gap.
   - `src/journal.rs`: limits of 100 000 records and 30 days, positions do not repeat.
   - `tests/cli.rs`: `events --after` prints `deleted` with `deleted_for`; cursors of another form -
     exit code 1; a cursor ahead - a warning; `events --wait` returns an event written during the
     wait and waits no longer than the deadline; `watch` as a process prints a new message and a
     deletion; two `watch` get the event once each; `--plain` and the limits of `--interval`, `--wait`.

## With a live Viber (by hand, before a release)

| What | How | Expected |
| --- | --- | --- |
| Latency (SC-001, SC-007) | `viberdb watch --format json`, from a phone: a message, an edit, a reaction, a deletion for me and for everyone | each event within 5 s, `deleted_for` correct |
| Idle (SC-003) | `watch` for an hour without chatting; `strace -f -e trace=write,pwrite64` or `iotop` | 0 bytes to disk, CPU < 0.1% |
| Several watchers (SC-002, SC-004) | 3 `watch` and `events` every 10 s, 20 messages; `info` -> `sync_report` | each event once for each watcher; `synced` in `.db.json` changes once per change |
| Burst (SC-006) | the machine without network for 10 minutes with active groups, then network | all messages in order, without repeats |
| `events --after` (US4) | take a cursor, delete one message for me and another for everyone, `events --after` | two `deleted` |
| Community cleanup (FR-025) | restart Viber 29.x with communities that have a history of more than 100 | no `deleted` |
| Rebuild (FR-018) | `viberdb --refresh chats` while `watch` is running | one gap warning (or none: the old cache was compared) |
