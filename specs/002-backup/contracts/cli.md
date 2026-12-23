# Contract: command line

## `viberdb backup DIR [--no-files] [--force]`

- The source is the profile (`--profile`, `--account`, `--machine-id`, `--user`, `--key`, `--downloads`,
  `--refresh` as in the other commands); without `--account` - all profile accounts with `viber.db`.
- `DIR` must exist (otherwise exit code 1, nothing is created); inside the Viber profile - exit code 1, also
  with `--force`; non-empty and without `viberdb-backup.json` - exit code 1 without `--force`.
- `--no-files` - only the history (without files, thumbnails and avatars).
- `--force` - accept a foreign non-empty directory; foreign files are not touched.
- With `--backup` or `--plain` - exit code 1 (the source of the backup is only the profile).
- A second run on the same `DIR` during the first one - exit code 1, `DIR` does not change.
- No space - exit code 1 before writing. The key did not fit, no accounts - exit code 1, the backup does not
  change.
- A profile schema newer than the known ones - the profile history is saved to `unsupported/`, exit code 1,
  hint `viberdb upgrade`.
- stdout - a summary per account in `--format`:

| Field | Type | Meaning |
| --- | --- | --- |
| `account` | string | phone |
| `path` | string | history file |
| `state` | string | local time of the profile state |
| `messages` | number | messages in the backup history |
| `new_messages` | number | profile messages that were not in the backup |
| `files` | number | files copied by this run (with thumbnails and avatars) |
| `missing_files` | number | message files that are neither in the backup nor on the machine |
| `deleted` | number | messages with the "deleted in Viber" mark |
| `bytes` | number | written to `DIR` by this run |

- stderr is empty on success; warnings - the answer is from the previous cache (001), `DIR` could not be
  made private.

## `viberdb backup --check [--repair] DIR`

- Exit code 0 - the backup is intact (after `--repair` - if no problems are left), otherwise 1.
- stderr - one line per problem: `<path relative to DIR>: <what>` (`missing`, `size`, `md5`,
  `damaged`, `extra`, `removed`, `restored`); without message text.
- stdout - a record per account: `account`, `files`, `problems`, `removed`, `restored`.
- `--repair` without `--check` - argument parsing error, exit code 1.

## Global `--backup DIR`

- Opens the history of a backup account: `--account PHONE`, otherwise the default account of the manifest.
- Work: `info`, `chats`, `contacts`, `messages` (with `--files` - paths inside the backup), `search`,
  `attachments` (files from the backup, `--copy-to` copies from it), `sql`.
- Exit code 1 with an explanation: `decrypt`, `watch`, `events`, `backup`; `--backup` together with `--plain`.
- Records of marked messages: `deleted_in_viber` (local time), `deleted_for` (`everyone`, `me`);
  other records do not have these fields.

## `info --backup DIR`

Fields: `backup` (path), `created`, `updated`, `viberdb`, `machine`, `platform`, `accounts` (list:
`id`, `nick`, `default`, `in_profile`, `state`, `viber_version`, `schema_version`, `key_scheme`,
`messages`, `deleted`, `files`, `schema_changes`), and for the selected account - `account`, `decrypted`
(history path), `schema_version`, `schema_described`, `viber_version`, `events`, `chats`, `contacts`,
`last_event`.

## `uninstall`

Does not touch backup directories (FR-021): it deletes only the cache and the installed command.
