# Contract: command line

The viberdb interface changes in this feature. The rest of the command behavior does not change.

## Removed

| What | Was |
| --- | --- |
| `viberdb get-viber` | download of the Viber libraries (Linux) |
| `viberdb build-helper` | build of `viberdb-unsee` |
| `--viber-dir DIR`, `VIBER_DIR` | the Viber installation directory |
| `--max-age SECONDS`, `VIBERDB_MAX_AGE` | the age of the copy in the cache |

A run with a removed or wrong option ends with an argument parsing error with exit code 1
(constitution, V: on error the exit code is 1), not with exit code 2, which argument parsing gives
by default.

## Kept

- `--refresh`: recreate the account cache from scratch.
- `--key HEX`: the key as hex digits (an even number of them, otherwise exit code 1); there is no key search.
- `--machine-id ID|FILE`: the id of the machine the profile comes from, as a value or a file; by
  default `<profile>/machine-id`, then the id of this machine (`/etc/machine-id`, on macOS
  `IOPlatformUUID`, on Windows `MachineGuid`).
- `--user NAME`: the OS user who owns the profile, for the `username` scheme; by default the owner of the
  profile directory, then `$USER`.
- `--profile DIR`: the profile directory or its copy; by default `~/.ViberPC`, on macOS
  `~/Library/Application Support/ViberPC`, on Windows `%APPDATA%\ViberPC`.
- `--account PHONE`: the profile account (with "+" or without); by default the account marked in
  `config.db` as the default account (`IsDefault`), otherwise the first one with `viber.db`; an unknown one -
  exit code 1 with the list of accounts. With `--plain` - the phone of the owner of the copy (by default the owner is
  contact 1).
- `--plain FILE`: an already decrypted copy; no profile, key or cache is needed.
- `decrypt -o FILE [--force]`: a target inside the Viber profile - refused, exit code 1 (even with `--force`); a target that is a
  directory - refused, exit code 1; an existing file that is not an SQLite database is replaced only with
  `--force`, otherwise exit code 1; an SQLite database is replaced. Without `-o`, the command syncs the cache and prints its path.
  The file content is the synced cache.
- `sql QUERY` - one reading query against the cache (FR-016, FR-017): allowed are reads, `SELECT`,
  recursive CTEs, functions except `load_extension`, reading pragmas (`table_info(T)` and similar with
  a table name, `user_version` and similar without a value). Writes, `ATTACH`, `VACUUM` (including
  `VACUUM INTO`), temporary tables, pragmas with assignment - exit code 1 and
  `sql only reads: this statement would write or change the connection`. Already done in PR #82.

## `info`

- Removed fields: `viber_dir`, `viber_found`, `viber_downloaded`, `unsee`.
- Added fields: `cache` (the path of the copy), `synced` (the time of the last sync),
  `sync` (`fresh` - synced now, `current` - there were no changes, `stale` - an answer from the previous cache),
  `sync_report` (the sync report of this run: `rebuilt`, `pages`, `rewritten`, `added`, `cut`,
  `wal_frames`, `attempts`; data-model, SyncReport).
- By 014 FR-008: `schema_version` (the number from the last `Versions` record, `69.0.0.0` -> 69),
  `schema_described` (`false` - the schema version is not described in the documentation) and `viber_version`
  (`Settings.ViberVersion`).
- Kept: `decrypted` (the path of the copy the command works with; with `--plain` - the path of the copy) and `cached`
  (`true` if the sync wrote nothing).

## Messages and exit codes

| Case | Code | stderr |
| --- | --- | --- |
| the key did not fit | 1 | `no key opened <db> (tried: ...)` + a hint about the machine id |
| the format is not recognized | 1 | `viber.db: unsupported encryption (reserve N, ...)` |
| the file is damaged | 1 | `viber.db: page N: ...` |
| 5 failed reads, a cache exists | 0 | `viberdb: Viber kept writing; the data may lag behind (cache of <time>)` |
| 5 failed reads, no cache | 1 | `... kept changing while it was read; try again` |

The key does not appear in any message.
