# Data Model: Search in chats and contacts

## Search query (`history::Query`, `history::Matcher`)

- Filters (joined by "and"): chats (`--chat`, `--kind` -> a list of chat ids; an empty list finds
  nothing), period (`--since`, `--until`), author (`Author::Me` or `Author::Contact(id)`), types (a
  set of codes and `unknown`), deleted (`--deleted`).
- Pattern (`Matcher`, optional): substring, whole words, regular expression (with or without whole
  words), word forms, fuzzy; with `--meta` the whole JSON of `Info` too.
- Order: newest first (default) or oldest first (`--oldest`); limit: matches, not context lines.
- Rule: without a pattern and without a filter the query is refused (exit code 1).

## Match (`history::Message` + `history::Hit`)

- A message record as in `messages` (every field unchanged) and `match`: `text`, `file_name`,
  `link`, `contact`, `pin`, `invite`, `meta` - the first field of this order that matched; null for
  a context record.
- `hit`: true for a match, false for context; `block`: the number of the context block from 1, null
  without context.

## Context block

- A chat, the range of positions of its messages in time order, the matches inside.
- Rules: ranges of one chat that overlap or touch are one block; a block never crosses a chat; it
  stops at the first and the last message of the chat.

## Summary row (`search --summary --by chat`)

- `chat_id`, `chat`, `kind`, `messages` (matches in the chat), `first`, `last` (local time of the
  first and the last match). No texts, file names or links (SC-006).

## Contact (`history::Contact`)

- `id`, `name` (as shown: the address book name, else the Viber name), `book_name`
  (`Contact.Name`), `client_name` (`Contact.ClientName`), `phone` (`Contact.Number`), `in_book`
  (`book_name` not empty, R12).
- Record of `contacts`: `id`, `name`, `phone` (null without `--phones` when not in the book and not
  the owner), `match` with `--grep` (`name`, `client_name`, `phone`).
- Resolved by `--from`: `me`, id, exact name, phone, unique part of a name.

## Chat (`history::Chat`)

- As before, and `others`: the contact ids of the other members.
- Record of `chats`: as before, `phones` without the phones that are hidden (FR-019), `match` with
  `--grep` (`name`, `phone`, `member`).

## Phone (`history::phone`)

- Digits only; equal when the last `min(9, len(query), len(number))` digits are equal (a query of 7
  digits or more), else the digits of the query are a part of the digits of the number.

## Message record, new field

- `forwarded`: true / false; null for type `deleted`. After `edited`.
