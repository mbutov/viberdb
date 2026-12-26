# Feature Specification: Chat export

**Feature Branch**: `003-chat-export`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-24); docs and live quickstart checks are open (tasks T020, T021)

**Input**: User description: "Chat export: the history of one chat into a separate directory together with all its photos, videos and files, in a form a person can read without viberdb, and in a machine-readable form (JSON Lines). Replies, reactions, edits, deleted messages, files that are not on disk, stable file names, a repeated run into the same directory, a date range, group chats."

## Clarifications

### Session 2026-12-22

- Q: Which export forms for reading? -> A: as in Telegram: HTML and a machine-readable form (JSON Lines); no Markdown.
- Q: Repeated export into the same directory: what to do with a message deleted in Viber after the previous export? -> A: archive: the old text and file stay, marked "deleted in Viber" with a date.
- Q: How to handle messages deleted in Viber in the export, the backup (002), when adding sources (`backup --add`, 004) and in the comparison (012)? -> A: one rule: a message deleted in Viber stays with its old content and the mark "deleted in Viber" with the time when the deletion was noticed (owner decision 2026-12-22; FR-015).
- Q: What does `--force` do? -> A: one rule in all commands, as for `decrypt -o`: an existing target of the same kind that viberdb writes (here - any viberdb export directory, whatever chats it holds) is updated; everything else - only with `--force` (owner decision 2026-12-22; FR-009).
- Q: One chat at a time or several? -> A: several chats with one command: each in its own subdirectory, plus a shared table-of-contents page, as in Telegram (FR-001, FR-019).
- Q: Are avatars and stickers needed? -> A: avatars of members and of the chat are needed (FR-017); sticker images are not: a sticker is shown with the mark "sticker" (FR-018).
- Q: Does an export update the previous one? -> A: yes: a repeated export into the same directory updates the previous export (FR-008), including an export of several chats.
- Q: Which message does a repeated export mark "deleted in Viber"? -> A: an export message that is not in the source - only under the backup period rule (002 FR-024: not older than the oldest message of the account in the source) and only if it falls within the export period (`--since`/`--until`); `deleted_for` - as in the backup (002 FR-023) (owner decision 2026-12-23; FR-021).
- Q: Can a chat be added without `--force` to a directory where other chats are already exported, and how is an export of one chat laid out? -> A: yes: a target of the same kind is any viberdb export directory; the chat is added to the export and to the table of contents, the other chats stay as they were; an export of one chat is laid out the same way as of several: a subdirectory by chat id and a shared table of contents (owner decision 2026-12-23; FR-008, FR-009, FR-019).

### Session 2026-12-23

- Q: Where are the avatars of members and of the chat? -> A: a contact avatar is the file `<account>/Avatars/<Contact.DownloadID>` (JPEG without an extension), a group picture is `<account>/Icons/<ChatInfo.IconID>.jpg`, a one-to-one chat uses the avatar of the other person (checked on live profiles 2026-12-23; FR-017).
- Q: Does Viber store the emoji of a sticker? -> A: no: the database has only the sticker number (`Messages.StickerID` in 27.x, `Events.Body` in 29.x), there are no emoji and no sticker tables; on the page a sticker is the mark "sticker", the number is in JSON Lines (checked on live profiles 2026-12-23; FR-018).

### Session 2026-12-24 (decisions of the agent in the plan, for the owner to review)

- Q: How are the pages split? -> A: always one page per month plus a chat page with the months; a chat id subdirectory per chat (research R2).
- Q: Are reactions optional? -> A: no: always in the export, on the page and as records (research R1).
- Q: Is `export` a tool of the MCP server? -> A: no: it writes files, as the other writing options (011).
- Q: Can one export directory hold chats of several accounts? -> A: no: one account per export directory; another account is refused (data-model).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - A chat that opens without viberdb (Priority: P1)

The owner saves the history of one chat together with photos, videos and files into a separate directory and opens it in a normal browser: on another machine, without Viber, without viberdb and without a network.

**Why this priority**: This is the goal of the feature: to save a conversation (a family chat, a conversation with a repairman, a work chat) so that it can be read years later or handed over on a USB stick.

**Independent Test**: `viberdb export <chat> -o ./family`, copy `./family` to a machine without viberdb, open `index.html` in a browser with the network off; compare the number of messages and found files with the output of `viberdb messages <chat>` and `viberdb attachments <chat>`.

**Acceptance Scenarios**:

1. **Given** a chat with texts, photos, videos, voice messages and files, **When** the owner runs `export CHAT -o DIR`, **Then** the directory gets a reading page, a JSON Lines file with all messages and copies of all attachments found on disk, and the page shows photos and links to the other files from the same directory.
2. **Given** an attachment that Viber did not download on this machine, **When** the owner exports the chat, **Then** the message is in the export, and in place of the file there is the mark "file not downloaded" with the name and size from Viber data; if only a thumbnail exists, the export shows it with the mark "thumbnail only".
3. **Given** a finished export, **When** the owner opens its page without a network, **Then** the browser makes no network requests and runs no scripts.
4. **Given** `DIR` inside the Viber profile, **When** the owner runs the export, **Then** viberdb refuses and writes nothing.

---

### User Story 2 - Update the export with a repeated run (Priority: P2)

From time to time the owner repeats the export of the same chat into the same directory, and the export gets new messages and files without duplicates and without copying again.

**Why this priority**: A chat archive lives for a long time; without an update the owner copies gigabytes again each time or gets several copies of one file.

**Independent Test**: Export a chat, send a message with a photo to it, repeat the same command; compare the directory contents before and after.

**Acceptance Scenarios**:

1. **Given** an export of a chat in `DIR` and one new message with a photo, **When** the owner repeats the export into the same directory, **Then** the export gets the new message and one new photo, and the files already copied are not rewritten and keep their names.
2. **Given** an attachment that was "not downloaded" at the first export, and that Viber downloaded later, **When** the owner repeats the export, **Then** the file is copied and the mark disappears.
3. **Given** a non-empty `DIR` that is not a viberdb export directory (unrelated files), **When** the owner runs the export without `--force`, **Then** viberdb refuses and changes nothing; a viberdb export directory with other chats does not cause a refusal (User Story 4, scenario 4).
4. **Given** a message deleted in Viber after the previous export, **When** the owner repeats the export, **Then** the old text and file stay in the export with the mark "deleted in Viber" and the date when the deletion was noticed.

---

### User Story 3 - Part of the history for a period (Priority: P3)

The owner exports only the messages for a period (for example, the conversation about a renovation in August) to give it to a third party or attach it to documents.

**Why this priority**: Useful, but needed less often than a full export; without a period the owner can edit a full export by hand.

**Independent Test**: `viberdb export <chat> --since 2026-08-01 --until 2026-09-01 -o ./repair`; make sure the export has only messages and files of this period.

**Acceptance Scenarios**:

1. **Given** a chat with messages for a year, **When** the owner sets `--since` and `--until`, **Then** the export contains only messages from this interval and only their attachments.
2. **Given** a reply inside the period to a message outside the period, **When** the owner exports the period, **Then** the export shows the quote from the reply data, without a link to the missing message.

---

### User Story 4 - Several chats in one export (Priority: P3)

The owner exports several chats with one command and gets one directory with a table of contents, like a Telegram export; a repeated run updates all chats.

**Why this priority**: A convenience on top of the export of one chat: the same pages, but in one action and with a shared table of contents.

**Independent Test**: `viberdb export Family Cottage -o ./archive`, open `./archive/index.html`: two chats with links; repeat with three chats: the third is added, the first two are updated.

**Acceptance Scenarios**:

1. **Given** two chats, **When** the owner runs `export CHAT1 CHAT2 -o DIR`, **Then** the directory has a subdirectory for each chat and a shared table-of-contents page with links to both.
2. **Given** an export of two chats, **When** the owner runs an export of the same chats and one more into the same directory, **Then** the first two chats are updated, the third is added to the export and to the table of contents.
3. **Given** an export of three chats, **When** the owner exports only one of them into the same directory, **Then** this chat is updated, the other two stay as they were.
4. **Given** an export of one chat in `DIR`, **When** the owner exports another chat into the same directory without `--force`, **Then** the second chat is added to its own subdirectory and to the table of contents, the first stays as it was.

---

### Edge Cases

- Group chat: each message shows its author; the list of members with their names at the time of the export is at the top of the page and in the export details.
- Reply to a message: the quote is shown and, if the original message is in the export, a link to it.
- Reactions: under the message - reactions with a count and, in a group chat, with the names of those who reacted; in JSON Lines - separate records, as in `messages --reactions`.
- Edited message: the last text is shown with the mark "edited"; Viber does not store the old text, and the export does not promise it.
- Message deleted for everyone: Viber erases the text and data; the export shows "message deleted" with the time and the author.
- Calls, pins, service messages: as an event line, without empty "messages".
- Sticker, location, contact: a sticker - with the mark "sticker" (Viber does not store the sticker emoji); a location - as coordinates in text, a contact - as a name and phone number.
- The file name from the sender contains `/`, `..`, control characters or a dangerous extension: viberdb forms the copy name (FR-006), the original name is shown only as text.
- The message text contains HTML markup or a script: it is shown as text and is not run.
- One file is forwarded to the chat several times: each time it is a separate record; copies with the same content are allowed in the export.
- A very large chat (hundreds of thousands of messages): the reading page is split into parts by month with a table of contents, so that the browser opens it without delay.
- A chat with no messages in the given period: the export is created empty, viberdb warns in stderr, exit code 0.
- `--plain FILE` (an already decrypted copy without a profile): the history is exported, there are no files; all attachments are in the state `no_profile` ("no profile", as in `attachments`, 010 FR-003), a warning in stderr.
- Not enough disk space or the run is interrupted: the export keeps no partly written files that look complete; a repeated run finishes the export.
- Viber writes to the database during the export: the export reflects one consistent state of the history (specification 001).
- The chat name is ambiguous: an error with a list of candidates, as in `messages`.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `export CHAT... -o DIR` MUST export the history of one or more chats, each given the same way as in `messages` (id, name, part of a name, phone number), into the given directory.
- **FR-002**: The export MUST contain a reading page in HTML format that opens in common browsers without viberdb, without a network and without scripts, and shows the time, author, text, replies, reactions, edit and deletion marks, photos and videos from the export directory, and links to the other files.
- **FR-003**: The export MUST contain a JSON Lines file with message records in the `messages --format json` format (with reactions) and with attachment fields: `file_path` - the path of the file copy relative to the export directory (null if there is no copy) and `status` - the attachment state with the `attachments` values (`file`, `thumbnail`, `missing`, `no_profile`; 010 FR-003). Messages with the mark "deleted in Viber" MUST carry the mark fields `deleted_in_viber` and `deleted_for` (002, FR-023).
- **FR-004**: The export MUST contain the export details: the chat, members, period, export time, viberdb version, the number of messages and the number of files by state.
- **FR-005**: viberdb MUST copy into the export directory each attachment found on disk (a file or only a thumbnail) and mark the ones not found; the file search is as in `attachments`.
- **FR-006**: The name of an attachment copy MUST depend only on the time and id of the message and on a safe extension (the safe extension is chosen as in `attachments --copy-to`, 010 FR-012; unlike the `--copy-to` copy name, the export copy name does not contain the sender name) and MUST NOT contain the file name, the sender name or other data from the conversation; on repeated runs the copy name of one attachment does not change.
- **FR-007**: All text from the conversation (messages, names, file names, links) MUST be shown on the page as text: without running markup or scripts and without loading anything from the network; links from messages open only on a click.
- **FR-008**: An export into an existing viberdb export directory MUST update it: for each chat from the command that is already in the export - add new messages and files, update edits, reactions and marks, and not rewrite unchanged files; a chat from the command that is not in the export MUST be added to the export and to the table of contents; a chat not named in the command MUST stay in the export as it was.
- **FR-009**: Without `--force` viberdb MUST refuse to write into a non-empty directory that is not a viberdb export directory (the general `--force` rule: a target of the same kind - any viberdb export directory, whatever chats it holds - is updated by FR-008, everything else - only with `--force`). With `--force` the export is written into such a directory: files with the names of export parts are replaced, other files are not touched.
- **FR-010**: viberdb MUST refuse to write the export inside the Viber profile.
- **FR-011**: The export directory and all written files MUST be accessible only to the owner.
- **FR-012**: `--since` and `--until` MUST limit the export to messages and attachments from the interval; the time format is as in `messages`. `--deleted` MUST keep in the export only messages deleted in Viber and their attachments (general rule, 005 FR-023).
- **FR-013**: An interrupted export MUST NOT leave partly written files under final names.
- **FR-014**: viberdb MUST print to stdout the export result in text, TSV and JSON Lines formats: `path` (directory), `chats`, `messages`, `files` (copied by this run), `already` (were already in the export), `missing` (not found), `bytes` (copied size), `first`, `last` (time of the first and last message); `messages`, `files`, `bytes`, `first`, `last` are shared summary names (005 FR-012); progress and warnings - to stderr.
- **FR-015**: A message deleted in Viber (for everyone or for me) after the previous export MUST stay in the export with its old text and file and with the mark "deleted in Viber" with the time when the deletion was noticed (general deletion rule, 002 FR-022; User Story 2, scenario 4).
- **FR-016**: The export MUST contain two forms, like a Telegram export: HTML for reading and a machine-readable form (JSON Lines with the fields of `messages` records); Markdown is not made.
- **FR-017**: The export MUST contain the avatars of the chat and its members found in the profile (for a group - the group picture, for a one-to-one chat - the avatar of the other person; Assumptions), and show them on the reading page; if there is no avatar, the page shows initials. Avatar copies MUST be named by the contact or chat id, without names from the conversation.
- **FR-018**: A sticker MUST be shown on the page with the mark "sticker": Viber does not store the sticker emoji (Assumptions). In JSON Lines a sticker record MUST contain the field `sticker_id` - the Viber sticker number. Sticker images MUST NOT be copied.
- **FR-019**: The export MUST put each chat into its own subdirectory named by the chat id (the name does not change between runs) and create a shared table-of-contents page with a list of chats (name, kind, number of messages, period) and links to their pages; an export of one chat MUST be laid out the same way as an export of several.
- **FR-020**: The export MUST work with `--backup DIR`: the history, message files and avatars are taken from the backup (002, FR-028), messages with the mark "deleted in Viber" - by FR-015.
- **FR-021**: On a repeated export, a message that is in the export but not in the source (profile or backup) MUST get the mark "deleted in Viber" (FR-015) only if its time is not earlier than the oldest message of the account in the source (period rule, 002 FR-024) and falls within the period of this export (`--since`/`--until`); other such messages MUST stay in the export without the mark. `deleted_for` MUST be set the same way as in the backup (002 FR-023): `everyone` - Viber erased the message for everyone, `me` - the message is not in the source; for a message with a backup mark (`--backup`) - from this mark.

### Key Entities

- **Export**: a directory with the history of one or more chats; for each chat - a subdirectory by chat id with a reading page, a JSON Lines file, export details, and attachment and avatar directories; a shared table of contents - always, also for one chat.
- **Message**: a record as in `messages`: time, author, type, text, reply, edit, reactions, attachment.
- **Attachment**: a message file; the state (`status`, as in `attachments`) - `file` (copied), `thumbnail` (only a thumbnail), `missing` (not downloaded), `no_profile` (no profile); the copy path - `file_path`; the copy name is stable.
- **Export details**: the chat (id and name), members, period, time and viberdb version of the last run; by them viberdb recognizes an export directory and the chats in it (FR-008, FR-009).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The export page of a chat with 10 000 messages opens in Firefox, Chrome, Safari and Edge without a network in 3 s and makes no network requests.
- **SC-002**: The number of message records in JSON Lines matches the output of `messages --reactions --format json` for the same chat and period; each attachment with the status `file` or `thumbnail` in `attachments` is in the export.
- **SC-003**: A repeated export with no changes in the chat rewrites no attachment files and finishes 10 times faster than the first one on a chat with 1 GB of attachments.
- **SC-004**: On a test chat with messages that contain HTML markup, scripts and file names with `..` and `/`, the page runs no scripts, and all copies are inside the export directory.
- **SC-005**: An export of a chat with 10 000 messages without attachments finishes in 5 s on the owner's work machine.
- **SC-006**: After the export is interrupted at any step, a repeated run gives the same result as an uninterrupted one.

## Assumptions

- The command is called `export`, the directory is given with `-o`; the final names of the command and parameters are set in the plan.
- The reading form is HTML: it opens with a double click on all three platforms and shows photos in place; one table-of-contents page and one page per month. Scripts and external resources are not used (principle III, II).
- The JSON Lines record format matches `messages`; new fields (`file_path`, `status`, `sticker_id`, the deletion mark `deleted_in_viber` and `deleted_for`) are added, existing ones do not change (principle V).
- The data source is the decrypted copy from the cache (specification 001); the search for attachment files is the same as in `attachments`.
- The export is a file that the owner asked for explicitly (principle II); `uninstall` does not delete it.
- For an edited message Viber stores only the new text; old texts do not get into the export.
- Sticker images are not part of the export. Viber does not store the sticker emoji, and there are no sticker tables in the database (checked on live profiles 2026-12-23): a sticker message has only the sticker number - `Messages.StickerID` in 27.x, `Events.Body` in 29.x (a schema migration moves the number there too). Sticker pictures exist in the profile only for some stickers.
- Avatars are taken from the profile (checked on live profiles 2026-12-23): a contact avatar is the profile file `<account>/Avatars/<Contact.DownloadID>` (JPEG without an extension), a group picture is `<account>/Icons/<ChatInfo.IconID>.jpg`, a one-to-one chat uses the avatar of the other person instead of a picture. Viber downloads avatars as they are shown, so many members have no file - the page shows initials.
- An export of all chats at once is given by listing the chats; there is no separate "all" parameter.
