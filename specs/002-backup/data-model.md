# Data Model: History backup

## Backup directory (BackupDir)

- Path `DIR`: exists before the run; not inside the Viber profile (also with `--force`).
- The backup directory marker is the file `viberdb-backup.json`. An empty directory (or one with only
  `.viberdb-backup.lock`) becomes a backup directory; a foreign non-empty one - only with `--force`, foreign
  files are not touched.
- Modes: `DIR` and subdirectories 0700, files 0600 (Unix); on Windows - the default user ACL.
- Lock: `.viberdb-backup.lock` - one run of `backup` (and `--check`) at a time.
- Layout - research R1.

## Manifest (Manifest, `viberdb-backup.json`)

A JSON object, written whole through a temporary file and a rename (the commit point of the run).

| Field | Meaning |
| --- | --- |
| `format` | manifest format version (1) |
| `viberdb` | the viberdb version that last updated the backup |
| `created`, `updated` | local time of the backup creation and of the last change |
| `machine`, `platform` | machine name and platform of the last change (`linux-x86_64`, ...) |
| `accounts` | list of accounts (below) |

Account (`accounts[]`):

| Field | Meaning |
| --- | --- |
| `id`, `nick`, `default` | phone, name, default account (from `config.db`) |
| `in_profile` | the account was in the profile at the last change (FR-027) |
| `history`, `generation` | history path relative to `DIR` and the generation number |
| `history_size`, `history_md5` | for `--check` |
| `history_format` | version of the viberdb history build rules (rebuild when it changes) |
| `fingerprint` | profile fingerprint (research R3) |
| `state` | local time of the profile state the history is built from |
| `viber_version`, `schema_version` | `Settings.ViberVersion` and the history schema (`Versions`) |
| `profile_schema_version` | schema of the profile database at the last change |
| `key_scheme` | `machine-id`, `username`, `explicit` (the key itself and the machine id are not written) |
| `messages`, `deleted` | messages in the history, of them with the "deleted in Viber" mark |
| `schema_changes[]` | schema migrations: `time`, `from`, `to`, `previous` (path), `size`, `md5` |
| `unsupported[]` | saved histories with an unknown schema: `time`, `schema`, `path`, `size`, `md5`, `fingerprint` |
| `files[]` | backup files (below), in the order they were added |

File (`files[]`):

| Field | Meaning |
| --- | --- |
| `path` | path relative to `DIR` |
| `kind` | `file`, `thumbnail`, `avatar` |
| `key` | key: of a message (`Token` or `c<ChatID>-<TimeStamp>`), for an avatar `contact-<id>`/`chat-<id>` |
| `token` | message token (for message files) |
| `name` | original name (`fileInfo.FileName`; for a thumbnail and an avatar - the source file name) |
| `size`, `md5` | size and MD5 of the copy |
| `source`, `source_size`, `source_mtime` | path on the machine, its size and modification time (ns) at copying |
| `added` | local time when it was added |

Rules: a file entry appears in the manifest only after the file is written; a file, once in the manifest,
stays (FR-006); for an avatar, the last added one is the newest (FR-028).

## Account history (History, `<phone>/history-<N>.db`)

- Viber tables - as in the profile at the last change, plus the carried-over rows of the previous history
  (research R4); there are no Viber triggers.
- viberdb tables (R5):

| Table | Columns | Meaning |
| --- | --- | --- |
| `ViberdbDeleted` | `EventID` (key), `Token`, `Noticed` (ms UTC), `DeletedFor` (`everyone`, `me`) | "deleted in Viber" mark |
| `ViberdbOrigin` | `EventID` (key), `Token`, `Schema`, `Profile` (1 - seen in the profile) | origin exceptions |
| `ViberdbMembers` | `ChatID`, `ContactID`, `Change` (`joined`, `left`), `Noticed` (ms UTC) | membership log |

- States of the account history:

```text
none -> first run -> generation 1
generation N -> profile changed (content) -> generation N updated in place, then manifest (research R12)
generation N -> cannot be updated in place -> generation N+1 (new file, then manifest)
generation N -> profile did not change -> generation N (nothing is written)
generation N -> profile schema is newer (known) -> previous/... + generation N+1 in the new schema
generation N -> profile schema is unknown -> unsupported/... + generation N, exit code 1
generation N -> account is not in the profile -> generation N, in_profile = false
run interrupted -> generation N whole (before or after the update, `.history-update` marks it), new files are extra
```

## Backup message (`--backup` record)

- The fields of a `messages`/`search` record (001) plus, only on marked ones: `deleted_in_viber` (local
  detection time, same form as `time`) and `deleted_for` (`everyone`, `me`).

## Summary (Summary)

One record per account: `account`, `path` (history), `state`, `messages`, `new_messages`, `files`
(copied by this run, together with thumbnails and avatars), `missing_files`, `deleted`, `bytes`
(written to `DIR`).

## Check (CheckReport)

One record per account: `account`, `files` (in the manifest), `problems`, `removed`, `restored`; problem
paths - in stderr, relative to `DIR`.
