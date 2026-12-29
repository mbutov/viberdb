---
title: "The commands of viberdb"
description: "The commands of viberdb for the Viber Desktop history: chats, messages, search, statistics, calls, members, contacts, attachments, links, export, following a running Viber."
---

# Usage

```bash
viberdb info                          # profile, account, key scheme, counts
viberdb chats --limit 20              # chats, newest first
viberdb messages "Family" --last 50
viberdb messages +375291234567 --since 2026-08-01
viberdb search "invoice" --chat 23
viberdb attachments 23 --copy-to ./files
viberdb --format json messages 23 > chat.jsonl
viberdb sql "select count(*) from Events"
viberdb decrypt -o viber-plain.db     # a plain SQLite copy for other tools
```

A chat is given by its id, its exact name, a unique part of the name or, for a direct chat, the phone
number of the other person; an ambiguous name fails with the list of candidates.
Times are local, `YYYY-MM-DD[ HH:MM[:SS]]`, or `@MS`: the milliseconds of the field `ts` of a
record, exact (to go page by page without losing the messages of one second).

Names are compared without case, "ё" as "е" and without the marks Viber puts around some names. A
phone is found in any form (`+375 29 123-45-67`, `80291234567`, `(029) 123 45 67`): only the digits
count, from 7 digits on the last 9 decide, fewer digits are a part of the number. `contacts --grep`
searches the name of the address book, the name a person gave in Viber and the phone; `chats --grep`
the chat name, the phone of the other person and the names and phones of group members. With
`--grep` each row says what it matched by, `match`: `name`, `client_name`, `phone` (contacts);
`name`, `phone`, `member` (chats).

## Commands

| Command | What it does |
| --- | --- |
| `info` | profile, accounts, key scheme, cache and its sync, schema and Viber version, counts, time of the last event; start here when something fails |
| `chats` | chats with ids, names, counts, last activity (`--grep`, `--kind group\|direct\|community`, `--member CONTACT`, `--all`, `--limit`; `--preview`: the beginning of the last message) |
| `contacts` | contact ids, phones, names (`--id`, `--grep`, `--chat`, `--with-messages`); `-o FILE` writes them as vCard or CSV ([address book](#address-book)) |
| `members CHAT` | the members of a chat: role, messages, the last one (`--all`, `--role`, `--sort`); `--history` the joins and leaves ([members](#members)) |
| `messages CHAT` | one chat in time order (`--since`, `--until`, `--last N`, `--reactions`, `--files`, `--deleted`) |
| `search [TEXT]` | messages by text and filters, newest first ([search](#search)) |
| `stats` | how many messages by chat, author, type, period, hour or day of week; without `--by` a summary ([statistics](#statistics)) |
| `calls` | the call log: the other party, direction, outcome, duration, newest first; totals ([calls](#calls)) |
| `links [CHAT]` | the links of a chat or of every chat: address, site, title of the preview; never opened ([links](#links)) |
| `attachments [CHAT]` | where the files of a chat (or of every chat) are on disk, with filters; `--copy-to DIR` copies them, `--summary` totals ([attachments](#attachments)) |
| `sql QUERY` | one reading SQL statement on the decrypted copy ([tables](schema.md), [codes](codes.md)); writes, `ATTACH`, `VACUUM INTO` and setting pragmas are refused |
| `watch` | follow a running Viber: new messages, edits, reactions, deletions as they come (`--chat`, `--reactions`, `--since`, `--interval`) |
| `events` | what was recorded after a cursor, deletions included, then the new cursor (`--after`, `--chat`, `--reactions`, `--limit`, `--wait`) |
| `decrypt` | sync the decrypted copy in the cache and print its path; `-o FILE` writes it into a plain SQLite file (never inside the profile; `--force` replaces a non-SQLite file) |
| `export CHAT... -o DIR` | write chats into `DIR` as pages a browser opens without viberdb, with their files and JSON Lines ([export](#export-of-chats)) |
| `diff OLD [NEW]` | what changed from one source to another (a backup copy, a decrypted file, a profile; without NEW the live history): new, edited, deleted ([backup copy](backup.md)) |
| `backup DIR` | make or update the backup copy of the history in `DIR` (for cron); `--check` checks it, `--repair` fixes it ([backup copy](backup.md)) |
| `forget DIR` | remove chosen messages from the backup copy for good; `--dry-run` shows what would go ([removing messages](backup.md#removing-messages-from-the-copy)) |
| `restore -o FILE` | with `--backup DIR`: a database for Viber with the history of the copy, which you put in place yourself ([bringing the history back](backup.md#bringing-the-history-of-a-backup-copy-back-into-viber)) |
| `docs` | the documentation for agents (`llms.txt`, `docs schema` the database for `sql`, `--full` the whole site, `--section TITLE` one section, `--lang ru` in Russian) from the binary, without network |
| `mcp` | an MCP server for agents on stdin and stdout ([MCP server](agents.md#mcp-server)) |
| `web` | the history in the browser, served on this computer ([web interface](web.md)) |
| `install`, `upgrade`, `uninstall` | the binary itself |

Global options: `--format text|tsv|json` (json = JSON Lines), `--profile DIR`, `--account PHONE`,
`--machine-id ID|FILE`, `--user NAME`, `--key HEX`, `--downloads DIR`, `--plain FILE` (an already
decrypted copy), `--backup DIR` (a [backup copy](backup.md)), `--refresh` (build the decrypted copy
anew instead of syncing it), `--phones` (also the phones of people outside your address book).

The phone of a person who is not in your address book (a group member, someone who wrote first) is
shown only with `--phones`: without it `sender_phone` and the `phone` of `contacts` are null, `chats`
leaves it out of `phones`, and such a person without a name is `contact N`. Your own phone and those
of your address book are always shown; `--grep` finds such a person by the phone anyway (`match`:
`phone`).
Data goes to stdout, diagnostics to stderr; the exit code is 1 on errors, a wrong option included.

## Search

```sh
viberdb search "invoice"                          # the text, file names, links, contacts, pins
viberdb search --from Ivan --type photo,file      # what Ivan sent, without a text
viberdb search "cottage" --kind group --since 2026-08-01
viberdb --format json search --deleted            # messages deleted in Viber
```

`search` looks case-insensitively, with "ё" as "е", in the text of messages, file names, link
previews (text, title, address), shared contacts (name, phone), pins and invitations, not in the quote
of a reply; `--meta` in the whole JSON metadata (keys and technical values too). Newest first, at
most `--limit` matches (200); when there are more, stderr says `N matches, M shown`.

How the text is read (without these options it is a part of the text; several words are one part):

* `--word` - whole words only: `кот` finds "кот" and "Кот пришёл", not "который" (letters of any
  alphabet, digits and `_` make words);
* `--regex` - a regular expression, case-insensitive: classes, groups, alternatives, quantifiers,
  `\b` word boundaries; no backreferences and lookaround, so any expression runs in time linear in the
  text (syntax: <https://docs.rs/regex/latest/regex/#syntax>); with `--word` it must match whole words.
  An error shows its place; an expression that matches an empty text is refused;
* `--forms` - any form of the words: `счёт` finds "счета", "счету", "счётом" (Snowball rules of
  Russian and English endings; a number or another word is a whole word; false matches such as "стал"
  and "сталь" happen);
* `--fuzzy` - words with typos: one edit (a letter added, dropped or changed), two in words longer
  than 7 letters; words up to 3 letters only exactly.

`--regex`, `--forms` and `--fuzzy` exclude each other; `--word` goes alone or with `--regex`. Several
words with `--forms` or `--fuzzy` must follow each other in the text.

Filters, joined by "and"; without a text at least one is needed:

* `--chat CHAT`, `--kind group|direct|community`, `--since`, `--until`;
* `--from CONTACT|me` - the author: a contact as a chat is given (id, exact name, unique part of a
  name, phone in any form) or `me`; an ambiguous name fails with the candidates;
* `--type TYPE[,TYPE...]` - the values of the field `type` (`text`, `photo`, `file`, `link`, `voice`,
  `deleted`, `typeN`, `unknown`, ...), repeatable; reactions are not searched;
* `--deleted` - only messages deleted in Viber: of type `deleted`, or marked in a backup copy (they
  keep their text there and are found by it).

A record is a message record with three more fields: `hit`, `block` and `match`, where it matched:
`text`, `file_name`, `link`, `contact`, `pin`, `invite` or `meta` (the first of them), null without a
text and for context.

Around the matches and overview:

* `--context N` (or `--context-before N`, `--context-after N`) - N messages of the same chat before
  and after each match, as they are (no filters). Matches whose messages overlap or touch make one
  block; blocks follow the order of their matches, messages inside a block go by time. `hit` is true
  for a match and false for context, `block` is the number of the block (from 1; null without
  context). In the text a match starts with `* `, blocks are separated by `--`. `--limit` counts
  matches, not context.
* `--oldest` - oldest first.
* `--summary` (`--by chat`, the only grouping) - a row per chat instead of the messages: `chat_id`,
  `chat`, `kind`, `messages` (matches), `first`, `last`; every match counts, `--limit` limits the rows;
  the most matches first. No texts: a cheap first look before reading.

## Members

`members CHAT` lists the members of a chat: `contact_id`, `name`, `client_name`, `phone`, `me`, `role`
(`member`, `admin`, `watcher`, `limited`; Viber keeps no owner of a group), `messages` and `last` (theirs
in this chat), `is_member`. Admins come first, then by name (`--sort messages|last|name`); `--role
ROLE[,...]` keeps some roles. `--all` adds former members (`former`), those a backup copy noticed leaving
(`left_noticed`), and authors who are not in the list (`is_member` false). The list of a community or a
channel may be incomplete: stderr says so. `chats --member CONTACT` lists the chats a person is in, with
their `role`.

`members CHAT --history` lists who joined, left or was removed and by whom, from the service messages
Viber keeps (`time`, `contact_id`, `name`, `action` `joined`, `left`, `removed`, `by_contact_id`, `by`);
on a backup copy also the changes it noticed between two updates (`noticed` true, the time it noticed
them), unless Viber keeps the same event.

## Message records

JSON fields: `time` (local), `ts` (epoch ms), `chat_id`, `chat`, `outgoing`, `sender` (`me` for own
messages), `sender_phone`, `sender_id` (the contact id of the author: `id` of `contacts`, `contact_id` of
`members`; the owner's for own messages, null when the history names none), `type`, `text`, `token`,
`reply_to`, `reply_text`, `file_name`,
`file_size`, `file_md5`, `payload_path`, `thumbnail_path`, `edited` (the text was changed; it is the
new one), `forwarded` (the message was forwarded: Viber keeps a mark of it; null for a message whose
content Viber erased, type `deleted`), and `local_path` with `--files`.
`token` and `reply_to` are 64-bit integers above 2^53: parse them without losing precision.
From a backup copy (`--backup`), a message deleted in Viber after it got into the copy also has
`deleted_in_viber` (local time it was noticed) and `deleted_for` (`everyone`, or `me`: gone from the
profile - deleted for oneself, the chat cleared or the history not restored); other records have no such
fields.

`type`: text, photo, video, sticker, location, voice, formatted, link, contact (the text is the name
and the phone), file, pin, deleted, service, call, reaction (with `--reactions`), `typeN` for unknown
codes, `unknown` without a code. A record of type `call` also has `call_media` (null: Viber does not tell
audio from video), `call_outcome` (`connected`, `not_connected`, `answered_elsewhere`), `call_type` and
`call_status` (the codes of Viber, see [codes](codes.md#calls)) and `duration` (seconds, null when not
recorded).

## Statistics

`stats` counts the messages of the history (as `messages` shows them: an edit is not counted apart,
reactions are not counted) and prints no text. Without `--by` one summary record: `messages`,
`incoming`, `outgoing`, `first`, `last`, `files`, `bytes`, `unsized`, `chats` with `direct_chats`,
`group_chats`, `community_chats`, and `authors`.

```bash
viberdb stats                                  # the whole history in one record
viberdb stats --by chat --limit 10             # the ten chats with the most messages
viberdb stats --by month --since 2026-01-01    # every month of the year, empty ones too
viberdb stats --by from,type --chat Family     # who sends what in Family
```

`--by` takes one or two of `chat`, `from`, `type`, `year`, `month`, `week` (ISO, `2026-W33`), `day`,
`hour`, `weekday` (1 = Monday). A row has the values of its dimensions (`chat_id`, `chat`, `kind`;
`contact_id`, `contact`, `phone`; `type`; `period`; `hour`; `weekday`, `weekday_name`) and the counts of
the summary. Rows of chats, authors and types: the most messages first (`--sort
messages|bytes|first|last|name`); periods, hours and days in time order, with zeros (every hour and day,
every period from the first to the last, or within `--since` and `--until`). Filters as in `search`:
`--chat`, `--kind`, `--from`, `--type`, `--deleted`, `--since`, `--until`; `--limit N` says on stderr how
many rows are left out. Sizes in the text are KB, MB, GB, in TSV and JSON bytes.

## Calls

`calls` lists the calls of the history, newest first (`--oldest`, `--limit N`): the time, the chat, the
other party (`contact_id`, `contact`, `phone`), `direction` (`incoming`, `outgoing`), `call_outcome`,
`duration` (`h:mm:ss` in the text), `kind` (`direct`, `group`) and the codes. The outcome: status 9 -
`answered_elsewhere` (on another device of the account), 6 - `not_connected` (no answer, declined or
cancelled: Viber does not tell them apart), otherwise `connected` when the duration is more than 0. Viber
writes only the calls of this computer: a call made or answered only on the phone is not there. The time is
when the call was placed, for an answered incoming call - when it was answered, so the two sides of one call
can differ by the ringing time.

```bash
viberdb calls --with "Ivan" --since 2026-12-01      # the calls with Ivan this month
viberdb calls --missed --since 2026-12-25           # who called and did not get through
viberdb calls --summary --by with                   # with whom and how long, most talk first
```

Filters (all must hold): `--with CONTACT`, `--chat CHAT`, `--since`, `--until`, `--direction
incoming|outgoing`, `--outcome OUTCOME[,...]`, `--missed` (incoming `not_connected`; the record has
`called_back`, the time of the first outgoing call to the same person after it), `--deleted` (marked in a
backup copy). `--media audio|video` shows nothing: Viber does not store it. `--summary --by
with|chat|month|year` gives a row per value: `calls`, `incoming`, `outgoing`, `missed`, `duration`
(seconds), `first`, `last`.

## Following Viber

`watch` prints what Viber records while it runs, one event per line, until it is stopped; `events`
prints what came after a cursor and exits, for an agent that looks from time to time:

```sh
viberdb watch --format json                          # everything from now on
viberdb watch --chat "Cottage" --since 1h            # one chat, the last hour first
viberdb events --format json                         # only the current cursor
viberdb events --after 141146.1908.12 --format json  # what came since, the new cursor last
viberdb events --after 141146.1908.12 --wait 60      # the same, waiting up to a minute for something
```

An event is a message record with `event` and `cursor` in front: `message` (new, incoming or
outgoing), `edited` (the new text, `edit_of` is the token of the edited message; also a call record
that changed), `reaction` (with `--reactions`), `deleted` (only `time` and `ts` of when the deletion
was noticed, `chat_id`, `chat`, `token` and `deleted_for`: `everyone` or `me`; never the text).

* Delay: an event appears 1-5 seconds after Viber records it. `watch` looks at the size and time of
  `viber.db` and its WAL every 2 seconds (`--interval`, 0.2-60) and syncs the decrypted copy only after
  a change, at most once per interval while Viber keeps writing. Without changes it writes nothing to
  disk and barely uses the processor.
* Several followers: `watch`, `events` and other commands share the decrypted copy; the first one that
  notices a change syncs it, the others wait for that sync and read its result. Each has its own
  cursor; viberdb keeps none.
* Deletions: every sync, whoever runs it, compares the messages on the pages it rewrites and writes
  the deleted ones into a deletion journal next to the copy (no text; the last 30 days, at most 100 000
  records). So `events --after` reports deletions too. Messages Viber removes itself when it cleans
  communities (it keeps the last 100 events of each) are not deletions.
* The cursor is `EVENT.REACTION.DELETION`: the last event id, reaction id and position in the
  deletion journal. Another form exits with code 1; a cursor ahead of the history (another account, an
  older database) warns and goes on from the current end. When the copy was built anew without the old
  one to compare with, a warning says that deletions before may be missed.
* `events --wait SECONDS` (up to 120): when nothing came after the cursor, wait for the first event as
  `watch` does; the MCP tool `events` uses it. With `--plain` it returns at once; `watch` refuses
  `--plain` (a decrypted copy does not change). `watch` and `events` refuse `--backup` (exit code 1):
  they follow a running Viber.
* `watch` stops on Ctrl+C, when its reader goes (closed pipe) and when the cache is removed
  (`uninstall`).

## Address book

`contacts` records have `id`, `name`, `phone`, `client_name` (the name the person gave in Viber),
`birthday` (`YYYY-MM-DD`, empty when unknown) and `in_address_book`. The choice narrows them, all at
once: `--grep TEXT`, `--chat CHAT` (its members), `--with-messages` (people you have messages with).

`contacts -o FILE` writes them into a file instead, by its extension: `.vcf` - vCard cards (name, phone
in the international format, the name in Viber as a nickname, the birthday, the category Viber, a card id
that stays the same between runs) that Google Contacts, the Contacts of macOS and iOS, Android, Thunderbird
and Outlook import; `.csv` - a table (`id`, `name`, `client_name`, `phone`, `birthday`,
`in_address_book`; UTF-8 with a BOM, `;` between fields). `--as vcard|csv` for another extension. Only the
people of your address book by default, every contact Viber knows with `--all-known` (their phones with
`--phones`); `--photos` puts the photos found in the profile (or the backup copy) into the cards. The file
is private; a file inside the Viber profile is refused; an existing file that is not a vCard or CSV file
needs `--force`; `-o -` is refused (the export is a file). stdout gets a summary: `path`, `format`,
`contacts`, `skipped_no_phone`, `no_photo`, `bytes`.

```bash
viberdb contacts -o contacts.vcf --photos            # the address book with photos, for the phone
viberdb contacts --chat "Our house" -o house.csv     # the neighbours of a house chat, as a table
```

## Attachments

A file is found by the stored path, then by its name in the download folders, then by its md5 among
the downloads (only files of the same size are read), then as a thumbnail. Status `missing` means
Viber never downloaded it on this machine: opening the message in Viber downloads it. Viber Desktop does
not keep voice messages on disk, so they are `missing`. With `--plain` the files are not looked for: the
status is `no_profile`.

`attachments CHAT` lists the files of a chat in time order; without CHAT those of every chat, newest
first. Filters (all must hold): `--type photo,video,voice,file`, `--from CONTACT|me`, `--since`,
`--until`, `--found` (the file or its thumbnail is on disk) or `--missing`, `--deleted`. A record:
`time`, `sender`, `type`, `file_name`, `status`, `path`, `copied_to`, `token`, `chat_id`, `chat`,
`file_size` (by Viber), `disk_size` (on disk), `forwarded`.

```bash
viberdb attachments --type photo --from Ivan --since 2026-06-01   # Ivan's photos since June
viberdb attachments --summary --by chat                           # where the files are, chat by chat
viberdb attachments --found --copy-to ./files                     # every file found, by chat and month
```

`--summary --by type|chat|from|month` gives a row per group (`row` is `group`) and a total row (`row`
is `total`): `files`, `bytes` (by Viber), `unsized`, `found`, `disk_bytes` (each file on disk once),
`thumbnails`, `missing`, `no_profile`, `first`, `last`. `--orphans` adds the files of the downloads folders
that no message refers to (status `orphan`; in the totals the row `orphans`). `--copy-to DIR` copies as
`DIR/YYYY-MM/<time>_<sender>[_thumb].<ext>` (without a chat in `DIR/<chat id>/`), private to the user; a
file copied before is not copied again, another file of the same name gets `_N`; DIR may not be inside
the Viber profile.

## Links

`links CHAT` lists the addresses of a chat in time order, without CHAT those of every chat, newest first:
the URL of a link message (with `title`, the title of its preview) and every `http://` or `https://`
address in texts and captions. A record: `time`, `chat_id`, `chat`, `sender`, `url`, `title`, `domain`
(the site, without `www.`), `token`, `forwarded`. viberdb never opens them: no network.

```bash
viberdb links --domain youtube.com --since 2026-01-01   # videos sent this year (with m.youtube.com)
viberdb links --summary                                 # the sites, most links first
```

Filters: `--from CONTACT|me`, `--since`, `--until`, `--domain SITE` (and its subdomains), `--deleted`.
`--summary --by domain|chat|from|month` gives a row per value: `links`, `first`, `last`.

## Export of chats

```bash
viberdb export Family "Cottage" -o ~/viber-export
```

`DIR/index.html` lists the chats; each chat is in `DIR/<chat id>/` with a page of the chat (members,
details, months), a page per month with the messages, replies, reactions, photos and videos in place
and links to the other files, `messages.jsonl` (the records of `messages --reactions --format json`
with `file_path` and `status` of the attachment) and `export.json`. The copies of the files are
named by the time and the token of the message, not by names from the conversation. The pages run no
scripts and load nothing from the network; texts of messages are shown as text.

The directory is private (0700). A repeated run into the same directory updates it: new messages are
added, files already copied are not written again, other chats of the export stay as they are; a
message Viber no longer has stays with the mark "deleted in Viber" and the time it was noticed (only
inside the period the source covers, as in the [backup copy](backup.md)).
`--since`, `--until` and `--deleted` limit the messages; a non-empty directory that is not an export
needs `--force`; a directory inside the Viber profile is refused.
