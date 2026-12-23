# Contract: command line

Changes of the interface of viberdb in this feature. Everything else stays.

## `search [TEXT]`

| Option | Meaning |
| --- | --- |
| `TEXT` | now optional: without it at least one filter is needed |
| `--from CONTACT\|me` | author: id, exact name, unique part of a name, phone, or `me` |
| `--type TYPE[,TYPE...]` | types of the field `type`; repeatable |
| `--kind group\|direct` | kind of chat |
| `--deleted` | only messages deleted in Viber (type `deleted`, or marked in a backup copy) |
| `--word` | whole words only |
| `--regex` | TEXT is a regular expression (case-insensitive; with `--word`: whole words) |
| `--forms` | forms of Russian and English words (stemming) |
| `--fuzzy` | words with typos: 1 edit, 2 for words longer than 7 letters; up to 3 letters exact |
| `--context N`, `--context-before N`, `--context-after N` | N messages of the same chat before and after each match |
| `--summary` | one row per chat instead of messages |
| `--by chat` | the dimension of the summary (only `chat`, the default) |
| `--oldest` | oldest first |

`--regex`, `--forms` and `--fuzzy` exclude each other; `--word` goes only with `--regex` or alone.
Existing: `--chat`, `--since`, `--until`, `--limit` (default 200; matches, not context lines; with
`--summary` rows of the summary), `--meta`.

Record: the fields of a message record, then `hit` (bool), `block` (number or null), `match`
(`text`, `file_name`, `link`, `contact`, `pin`, `invite`, `meta`, or null for context).
Summary record: `chat_id`, `chat`, `kind`, `messages`, `first`, `last`.

Text output with context: `--` between blocks, `* ` before a match, two spaces before context.

| Case | Code | stderr |
| --- | --- | --- |
| no TEXT and no filter | 1 | `search needs TEXT or a filter (--chat, --kind, --from, --type, --since, --until, --deleted)` |
| unknown type | 1 | `unknown type 'x'; types: text, photo, ...` |
| ambiguous `--from` | 1 | `N contacts match 'x', use the id:` and the list |
| no such contact | 1 | `no contact matches 'x'; see viberdb contacts` |
| bad regular expression | 1 | `--regex: ` and the error with the place |
| expression matches the empty text | 1 | `--regex: the expression matches an empty text (it would find everything)` |
| more matches than `--limit` | 0 | `viberdb: N matches, M shown (--limit)` |

## `chats --grep T`, `contacts --grep T`

- Names: case, "ё"/"е" and the isolation marks do not matter; `contacts` also searches the Viber
  name (`ClientName`); `chats` also the names and phones of group members.
- Phones: digits only; from 7 digits the last 9 digits (fewer for shorter queries or numbers) decide.
- With `--grep` each record has `match`: `chats` - `name`, `phone`, `member`; `contacts` - `name`,
  `client_name`, `phone`.

## `messages CHAT --deleted`, `attachments CHAT --deleted`

Only messages deleted in Viber (type `deleted`, or marked in a backup copy).

## Message records of every command

New field `forwarded` after `edited` (`messages`, `search`, `watch`, `events`).

## Global `--phones`

Without it the phone of a person who is not in the owner's address book (no `Contact.Name`) is null
in `sender_phone` and `contacts.phone` and left out of `chats.phones`; the owner's phone is always
shown. `--grep` and `--from` find such a person by phone anyway.
