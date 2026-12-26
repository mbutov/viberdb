# Feature Specification: Attachment and link summaries

**Feature Branch**: `010-attachments-links`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-27); a live check is open (task T013)

**Input**: User description: "Attachment and link summaries: all files, photos, videos, voice messages and links of one chat or of all chats, filters by type, sender and date, which ones are on disk and which are not, totals by size."

## Clarifications

### Session 2026-12-22

- Q: Show download files without messages? -> A: only with `--orphans`.
- Q: Where to take links from? -> A: from link messages and from addresses that start with `http://` or `https://` in the text and captions.
- Q: What are the names of the sender filter, the grouping and the fields? -> A: the sender is `--from CONTACT|me` (instead of `--sender`) and the dimension `from` - the convention for 005, 007, 010 (in 009 the other party of a call is `--with` and `--by with`; `diff`, 012, has no `--from` filter); the grouping is `--by`, `--summary` is a simple switch together with `--by`; the summary fields are the common names `files`, `bytes`, `first`, `last`; only found ones - `--found`; the record sizes are `file_size` (by Viber data) and `disk_size` (on disk); the link fields are `url`, `title`, `domain` (agreed 2026-12-22, the list of commands made more exact 2026-12-23; FR-002, FR-003, FR-005, FR-007).
- Q: What status does an attachment have if there is no profile (`--plain`)? -> A: `no_profile`; the export (003) uses the same value (agreed 2026-12-22; FR-003).
- Q: What does `--force` do for `--copy-to`? -> A: the common rule in all commands: a target of the same kind that viberdb writes is updated, anything else - only with `--force`. `--copy-to` replaces nothing: a file that is already copied (the same size and MD5) is not copied, and if the name matches another file, the copy gets a suffix; so it does not need `--force` (owner decision 2026-12-22; FR-012).
- Q: With which commands do `--backup` and `--plain` work? -> A: the common rule: each reading command works with `--backup` and `--plain` and is available as an MCP tool, unless its specification names it as an exception; `attachments` and `links` are not exceptions (owner decision 2026-12-22).

### Session 2026-12-23

- Q: Where does Viber store voice message files? -> A: nowhere: Viber Desktop does not save voice messages to disk (not a single file of 52 voice messages on Linux machines, the Windows profile has no audio files); the message has only a download id (`PttID` in 27.x, `Body` in 29.x) and the duration in milliseconds; so a voice message is usually `missing` (checked on live profiles 2026-12-23; FR-003, FR-004).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Attachments of all chats with filters (Priority: P1)

The owner or an agent gets a list of attachments not of one chat but of all chats at once or of one chat, and narrows it by type, sender and date: for example, "all PDFs the accountant sent this year" or "all videos for August".

**Why this priority**: Now `attachments` works only for one chat and without filters by type and sender; to find a file without remembering the chat, one has to go through the chats one by one.

**Independent Test**: `viberdb attachments --type video --since 2026-08-01 --until 2026-09-01` and `viberdb attachments CHAT --from NAME --type file`; compare with `viberdb messages CHAT --format json`, picking the records with files by hand.

**Acceptance Scenarios**:

1. **Given** a profile with attachments in different chats, **When** the owner runs `attachments` without a chat, **Then** viberdb shows the attachments of all chats, newest at the top; each record has the chat, time, sender, type, file name, size, status and path on disk.
2. **Given** `--type photo,video`, **When** the owner runs `attachments`, **Then** the output has only photos and videos.
3. **Given** `--from WHO` (contact id, name, part of a name, phone or `me`), **When** the owner runs `attachments`, **Then** the output has only the attachments of this sender; an ambiguous name is an error with a list of candidates.
4. **Given** `--missing`, **When** the owner runs `attachments`, **Then** the output has only the attachments that are not on disk, with the name and size from Viber data.

---

### User Story 2 - Totals by size and presence (Priority: P2)

The owner sees how many attachments there are and of what size in each chat and of each type, how many of them are on disk and how many are not downloaded.

**Why this priority**: It answers the questions "what takes up space" and "what will I lose if I reinstall the system"; without totals the owner counts them himself from the list.

**Independent Test**: `viberdb attachments --summary --by chat` and `viberdb attachments CHAT --summary --by type`; compare the sums with a count over the list `attachments --format json` of the same selection.

**Acceptance Scenarios**:

1. **Given** `--summary`, **When** the owner runs `attachments` with any filters, **Then** viberdb shows one line per group: the number of attachments (`files`), their size by Viber data (`bytes`), the number and size of the ones found on disk, the number of thumbnails only and the number of not downloaded ones, and a total line.
2. **Given** `--by chat`, `--by type`, `--by from` or `--by month`, **When** the owner runs `--summary`, **Then** the groups are chats, types, senders or months; without `--by` - types.
3. **Given** the same file on disk for several messages (forwards), **When** the owner looks at the total, **Then** the size by Viber data counts each message, and the size on disk counts each file once.

---

### User Story 3 - Links from the conversation (Priority: P3)

The owner or an agent finds links that were sent in one chat or in all chats: by sender, date and site.

**Why this priority**: Links are a common reason to search the history ("someone sent the link to the ad in July"); now they are found only by a text search, mixed with messages.

**Independent Test**: `viberdb links CHAT --since 2026-07-01 --until 2026-08-01` and `viberdb links --domain example.com`; compare with messages of type `link` in `messages CHAT --format json`.

**Acceptance Scenarios**:

1. **Given** a chat with link messages, **When** the owner runs `links CHAT`, **Then** viberdb shows one record per link: time, chat, sender, address (`url`), title from the preview (`title`, if any), site (`domain`) and message token.
2. **Given** `--domain SITE`, **When** the owner runs `links`, **Then** the output has only links to this site and its subdomains.
3. **Given** `--summary`, **When** the owner runs `links`, **Then** viberdb shows the number of links by sites (`--by domain` by default), in descending order.
4. **Given** a text message that has an address, but Viber did not make a link message from it, **When** the owner runs `links`, **Then** the address gets into the output if it starts with `http://` or `https://`; strings without a scheme (for example, `example.org`) are not counted.

---

### Edge Cases

- An attachment of an outgoing message: the path is where the file was on the owner's machine when it was sent; if it is no longer there, it is searched for in the same way as an incoming one.
- A voice message: type `voice`; Viber Desktop does not store voice message files on disk, so the status is usually `missing` ("not downloaded"); the size is from Viber data, if it is there.
- A message deleted for everyone: in a live profile Viber erases the file data - it does not get into the summary; in the backup history (`--backup`) a message with the mark "deleted in Viber" keeps the file (002, FR-022) - it is shown with the fields `deleted_in_viber` and `deleted_for`, and `--deleted` keeps only such messages (005, FR-023).
- `--backup DIR`: files are searched for only in the backup, the path points inside the backup; a file not in the backup is `missing`; `--copy-to` copies from the backup.
- An attachment without a size in Viber data: the size by Viber data is empty and is not counted in the total; the total reports how many attachments have an unknown size.
- Only a thumbnail is found: status `thumbnail`, the size on disk is the thumbnail size, in the totals it is counted separately from found files.
- A file found by MD5 with a different name: status `file`, the path is the found file.
- File names and link addresses from senders are data: in the text output control characters are replaced, links are not opened and not checked over the network.
- A link address with spaces, line breaks or a non-standard scheme (not http/https): shown as is in JSON Lines, escaped in text.
- `--copy-to` without a chat: the copies are put into subdirectories of chats by chat id; a repeated run does not copy what is already copied (the same size and MD5, FR-012).
- `--plain FILE`: the list and the totals by Viber data work, the status of all attachments is `no_profile` ("no profile"); searching and copying files is not possible, a warning goes to stderr.
- A filter gave no records: empty output, exit code 0.
- Viber writes to the database during the run: the summary shows one consistent state of the history (specification 001).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `attachments` MUST work both with one chat and without a chat (all chats of the account); with one chat - by time, without a chat - newest at the top.
- **FR-002**: `attachments` MUST filter attachments by type (`photo`, `video`, `voice`, `file`, several separated by commas), sender (`--from CONTACT|me`, as in 005), time range (`--since`, `--until`) and status (`--missing` - only `missing`; `--found` - only found ones, `file` and `thumbnail`), and also `--deleted` (005, FR-023); the filters act together. With `--backup` files are searched for only in the backup (002, FR-003).
- **FR-003**: An attachment record MUST contain the fields `time`, `sender`, `type`, `file_name`, `status`, `path` (the path of the found file or thumbnail, empty if not found), `copied_to` (the path of the `--copy-to` copy, empty without a copy), `token` and new ones: `chat_id`, `chat`, `file_size` (the size by Viber data, null if not recorded), `disk_size` (the size of the found file or thumbnail, null if not found), `forwarded` (005 FR-020), and for a message with the mark "deleted in Viber" - `deleted_in_viber` and `deleted_for` (005 FR-023). The status field `status` MUST take the values `file`, `thumbnail`, `missing` and the new `no_profile` (there is no profile, for example with `--plain`: files are not searched for).
- **FR-004**: The search for a file on disk MUST go in this order: the file at the path saved by Viber; a file with the same name in the download folders (`--downloads`, `<profile>/ViberDownloads`, `Documents/ViberDownloads` next to the profile, for a profile in the home directory - also `~/Documents/ViberDownloads` and the XDG documents folder); a file with the same MD5 among the files of the download folders of the same size (if the size is unknown - among all of them); a thumbnail at the saved path or in the `Thumbnails` directory of the account.
- **FR-005**: `--summary` MUST show, instead of the list, totals by groups (`--by chat|type|from|month`, default `type`): `files` (number of attachments), `bytes` (size by Viber data), `unsized` (attachments without a size), `found` and `disk_bytes` (number and size of found files), `thumbnails` (thumbnails only), `missing` (not found), `no_profile`, `first`, `last` (the common names in summaries, 005 FR-012), and a total line.
- **FR-006**: In the totals the size on disk MUST count each file on disk once, even if several messages refer to it.
- **FR-007**: `links` MUST show the links of one chat or of all chats with filters by sender (`--from`), time range, site (`--domain`, with subdomains) and `--deleted` (only deleted in Viber, 005 FR-023); a record contains `time`, `chat_id`, `chat`, `sender`, `url`, `title` (the preview title or null), `domain` (site), `token`, `forwarded` (005 FR-020), and for a message with the mark "deleted in Viber" - also `deleted_in_viber` and `deleted_for` (005 FR-023).
- **FR-008**: `links --summary` MUST show one line per value of `--by domain|chat|from|month` (default `domain`): `links` (number of links), `first`, `last`; the lines are in descending order of `links`.
- **FR-009**: `links` MUST take links from link messages and from `http://` and `https://` addresses in the text and captions of other messages.
- **FR-010**: viberdb MUST NOT access the network for links from the conversation: it does not open, check or load previews.
- **FR-011**: All new outputs MUST be in the text, TSV and JSON Lines formats; data goes to stdout, search totals and warnings go to stderr.
- **FR-012**: `--copy-to` MUST work with filters and without a chat; copies go only inside the given directory, with permissions for the owner only, with the name `YYYY-MM/YYYY-MM-DD_HHMMSS_<sender>[_thumb].<extension>` (without a chat - inside a subdirectory by chat id): the sender is the first 30 characters of the name, where everything except letters and digits is replaced with `_`; `_thumb` - for a thumbnail; the (safe) extension is the extension of the found file, and if it has none - of the file name from Viber data, if it is 1 to 10 Latin letters and digits, otherwise the copy has no extension; a directory inside the Viber profile MUST be rejected. Existing files MUST NOT be replaced: a file that is already copied (the same size and MD5) is skipped, and if the name matches another file, the copy gets the suffix `_N` (the common `--force` rule is met without the option).
- **FR-013**: Files in the Viber download folders that no message refers to MUST be shown only with the `--orphans` option; by default the summary describes the history.

### Key Entities

- **Attachment**: a file of a message: chat, time, sender, type, name, size (`file_size`) and MD5 by Viber data; status (`status`: `file`, `thumbnail`, `missing`, `no_profile`), path and size on disk (`disk_size`).
- **Link**: an address from a message (`url`): chat, time, sender, site (`domain`), preview title (`title`), message token.
- **Summary group**: a chat, type, sender or month with the numbers and sizes of attachments by status.
- **Selection**: a chat or all chats, type, sender (`--from`), range, status (`--missing`, `--found`), site.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For any chat, `attachments CHAT` with filters shows exactly the attachments that are obtained by selecting the records of `messages CHAT --format json` by the same conditions.
- **SC-002**: The `--summary` sums match a count over the list `attachments --format json` of the same selection: number, size by Viber data, size on disk.
- **SC-003**: `attachments --summary --by chat` over all chats of a profile with 20 000 attachments finishes in 10 s on the owner's work machine with an up-to-date cache.
- **SC-004**: No command of this feature makes network requests (checked by a run without network with the same result).
- **SC-005**: An agent, using `llms.txt` without other hints, finds "all PDFs from sender X for last month" and "how much space videos take" with one command each.

## Assumptions

- Attachments are messages of types `photo`, `video`, `voice` and `file`; stickers, locations and contacts are not counted as attachments.
- Filters and totals are added to the existing `attachments` command, links are a new `links` command; the names of options and fields follow the common convention (Clarifications).
- The `CHAT` argument of `attachments` becomes optional; the parsing of the chat (id, name, part of a name, phone) and of time is as in `messages`.
- The size "by Viber data" is the size that Viber recorded in the message data; the size "on disk" is the size of the found file.
- Viber Desktop does not store voice message files on disk (checked on live profiles 2026-12-23: on Linux, 27.x and 29.7, not a single file of 52 voice messages was found either in the profile or in the download folders; the Windows 29.9.2 profile has no voice messages and no audio files). A voice message in the database has only a download id (`Messages.PttID` in 27.x, `Events.Body` in 29.x; not a file number), the duration in milliseconds and sometimes the size in `Info`; so a voice message is usually shown as `missing`.
- The site of a link is the host name from the address without `www.`; addresses do not follow redirects (the network is not used).
- viberdb cannot download missing files (principle I and the network only for program updates): to do this, one has to open the message in Viber.
- The data source is the decrypted copy from the cache (specification 001).
