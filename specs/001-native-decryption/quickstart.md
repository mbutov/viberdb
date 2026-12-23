# Quickstart: checking the native decryption

## Without Viber (synthetic databases)

1. `cargo test` - the tests create SQLite databases, encrypt them with our own code in the SEE format (pages, a WAL with
   several transactions, an unfinished tail, frames of a past generation) and check:
   decryption, key search, cache sync (only the changed pages are rewritten), recreation
   after an interrupted sync, an answer from the previous cache under constant changes.
2. Both database schemas (27.x and 29.x): the same history in the 27.x layout (`Events` + `Messages`) and
   the 29.x layout (message fields in `Events`, reactions in `Reactions`), as in the test module `schema_tests`
   (`src/data.rs`).

## With live profiles (before the merge)

The reference is the decryption by the Viber driver (release 0.6.0, `decrypt -o ref.db`).

| Machine | Viber | What to do |
| --- | --- | --- |
| work machine, Linux | 27.3 | `viberdb decrypt -o new.db`, compare with the reference by tables and row counts |
| laptop, Linux | 29.7 | the same |
| Mac mini | 29.9.2 | a profile from a backup in a temporary directory, `--profile` |
| Windows VM | 29.9.2 | a live profile while Viber runs |

Expected: `integrity_check` = ok, the list of tables and the row counts match (SC-002).

## Performance and disk (SC-003, SC-004, SC-006)

- `--refresh chats` on a 100 MB database - no more than 1 s; a repeated `chats` without changes - no more than
  0.2 s.
- Send one message (VM -> laptop), run `info`: in the sync report, no more than 1% of the pages
  are rewritten.

## During a chat (SC-005)

- 100 runs of `messages <chat> --last 5` in a row while messages come from the VM: all finish
  with exit code 0, Viber works without errors.
