# Contract: command line

A new command; everything else stays.

## `export CHAT... -o DIR`

| Option | Meaning |
| --- | --- |
| `CHAT...` | one or more chats, each as in `messages`: id, name, part of a name, phone; an ambiguous one is an error with the candidates |
| `-o DIR`, `--output DIR` | the export directory; created when missing (private, 0700) |
| `--since TIME`, `--until TIME` | the period, the time format of `messages` |
| `--deleted` | only messages deleted in Viber (005 FR-023) and their attachments |
| `--force` | write into a non-empty directory that is not an export; files with the names of export parts are replaced, others are left alone |

Global options as in `messages`: `--profile`, `--account`, `--backup DIR` (FR-020), `--plain FILE`
(no files: every attachment `no_profile`, a warning), `--phones`, `--format` (of the summary).

Refusals (exit 1, nothing written): `DIR` inside the Viber profile; a non-empty `DIR` that is not an
export, without `--force`; an export of another account.

Summary record (stdout, one per run): `path`, `chats`, `messages`, `files`, `already`, `missing`,
`bytes`, `first`, `last`. Progress and warnings go to stderr; a chat with no messages in the period
gives a warning, exit 0.

The MCP server does not get `export`: it writes files (011, the writing options are not tools).
