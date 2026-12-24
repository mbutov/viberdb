# Data Model: Chat export

## Export (`DIR/viberdb-export.json`)

| Field | Type | Meaning |
| --- | --- | --- |
| `viberdb_export` | integer | format version, 1; its presence makes `DIR` an export (FR-009) |
| `account` | string | the account phone of the source (an export holds one account) |
| `chats` | array | one entry per chat: `id`, `name`, `kind` (`group`, `direct`, `community`), `messages`, `first`, `last` |
| `updated` | string | local time of the last run |
| `viberdb` | string | version of the last run |

Rules: written last (R7); a run for another account into the same `DIR` is refused.

## Chat details (`DIR/<chat id>/export.json`, FR-004)

| Field | Type | Meaning |
| --- | --- | --- |
| `chat_id`, `chat`, `kind` | | the chat |
| `members` | array | `contact_id`, `name`, `avatar` (relative path or null) |
| `since`, `until` | string or null | the period of the last run |
| `exported` | string | local time of the last run |
| `viberdb` | string | version |
| `messages` | integer | records in `messages.jsonl` (reactions not counted) |
| `files` | object | counts by `status`: `file`, `thumbnail`, `missing`, `no_profile` |

## Message record (`DIR/<chat id>/messages.jsonl`, FR-003)

The record of `messages --reactions --format json`, unchanged, plus:

| Field | Type | Meaning |
| --- | --- | --- |
| `file_path` | string or null | the copy relative to the export directory |
| `status` | string or null | `file`, `thumbnail`, `missing`, `no_profile`; null without an attachment |
| `sticker_id` | integer | only in a sticker record (FR-018) |
| `deleted_in_viber`, `deleted_for` | string | the deletion mark (FR-015, FR-021; 002 FR-023) |

Key: `Message::key()` (token, or `c<chat>-<ms>`). Order: time, then key. Reactions are records of
type `reaction` that point to their message by `reply_to`, as in `messages --reactions`.

## Run summary (stdout, FR-014)

`path`, `chats`, `messages`, `files` (copied now), `already`, `missing`, `bytes` (copied now),
`first`, `last`.

## States of an attachment

`file` -> copied; `thumbnail` -> only a thumbnail copied (`_thumb`); `missing` -> no copy, the page
shows "file not downloaded" with the name and size; `no_profile` -> `--plain`, no copy. A later run
moves `missing` or `thumbnail` to `file` when Viber downloaded the file (US2, scenario 2).
