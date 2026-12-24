# Research: Chat export

## R1. The command and its options

- **Decision**: `export CHAT... -o DIR [--since TIME] [--until TIME] [--deleted] [--force]`; the
  global options as for `messages` (`--profile`, `--account`, `--backup`, `--plain`, `--phones`,
  `--format` for the summary). Reactions are always in the export (no `--reactions`).
- **Rationale**: the spec names `export` and `-o` (Assumptions); a chat is given as in `messages`
  (FR-001); reactions are part of the page (edge case "Reactions").
- **Alternatives**: `--all` for every chat - rejected by the spec (Assumptions: chats are listed);
  `--html`/`--jsonl` switches - rejected: both forms are always made (FR-016).

## R2. The layout of the directory

- **Decision**:

  ```text
  DIR/
  |-- index.html            # the table of contents (FR-019)
  |-- style.css             # one style for every page
  |-- viberdb-export.json   # the marker and the list of chats: what makes DIR an export (FR-009)
  `-- <chat id>/
      |-- index.html        # the chat: picture, members, details, the months with counts
      |-- YYYY-MM.html      # the messages of a month
      |-- messages.jsonl    # the records (FR-003)
      |-- export.json       # the details of the chat (FR-004)
      |-- files/YYYY-MM/<name>   # copies of attachments (FR-005, FR-006)
      `-- avatars/<contact|chat>-<id>.jpg   # avatars (FR-017)
  ```

- **Rationale**: one page per month keeps a page of a large chat small (edge case "A very large
  chat", SC-001) and is the form the Assumptions give; one layout for one or several chats
  (FR-019); the chat id never changes, so the subdirectory does not move between runs.
- **Alternatives**: one page per chat - too large for 100 000 messages; pages by a fixed number of
  messages - links to a message would move when messages are added.

## R3. Writing HTML

- **Decision**: own code: one function escapes text for HTML (`&`, `<`, `>`, `"`, `'`), one for
  attribute URLs (only relative paths the export made, and `http`/`https` links of messages, shown
  as text with `href` and `rel="noreferrer noopener"`); pages are built from small functions per
  element (message, reply quote, reactions, attachment, event line). No template engine.
- **Rationale**: the pages are simple and fixed; a dependency would add more code than it saves
  (principle X). One escaping point is easy to test (SC-004).
- **Alternatives**: `askama`, `maud`, `minijinja` - a dependency for a few pages.

## R4. No network, no scripts

- **Decision**: every page has `<meta http-equiv="Content-Security-Policy" content="default-src
  'none'; style-src 'self' 'unsafe-inline'; img-src 'self' file:; media-src 'self' file:">`; no
  `<script>`, no external URLs in `src`/`href` of the page itself; links of messages open only on a
  click (FR-007).
- **Rationale**: the policy makes the browser refuse any request and any script even if an escaping
  bug let markup through (defence in depth for FR-007 and SC-004). Checked 2026-12-24 in Chrome over
  `file://`: images of the export directory show with `'self'` or `file:`, and are blocked with
  `'none'`; Firefox, Safari and Edge are checked in the tasks.
- **Alternatives**: no policy - relies on escaping only.

## R5. Copy names

- **Decision**: `files/YYYY-MM/YYYYMMDD-HHMMSS_<key>[_thumb].<ext>`: the local time and the key of
  the message (`Message::key`, the token, or `c<chat>-<ms>` without one, the same key as in the
  backup copy); `<ext>` - the safe extension of `attachments --copy-to` (010 FR-012); `_thumb` when
  only a thumbnail was copied.
- **Rationale**: FR-006: only time and id, stable between runs and between the profile and a backup
  (the token is the same in both).
- **Alternatives**: the event id - differs between a profile and a backup copy.

## R6. The update (FR-008, FR-015, FR-021)

- **Decision**: the previous `messages.jsonl` of a chat is the previous state. A run reads it into a
  map by key, reads the source for the export period, and writes: a source message (new or changed:
  text, edit mark, reactions, file state); a previous message that is not in the source - with the
  mark "deleted in Viber" when the period rule holds (the time not earlier than the oldest message of
  the account in the source, inside `--since`/`--until`), else unchanged; a previous message outside
  the period of this run - unchanged. A file is copied when the target name does not exist or its
  size differs; else it counts as `already`.
- **Rationale**: the export directory is its own state - no hidden database; the period rule is the
  one of 002 FR-024 (moved into `history` and used by both).
- **Alternatives**: a SQLite file in the export - one more format to keep; comparing pages - fragile.

## R7. Interruption (FR-013, SC-006)

- **Decision**: every file is written as `<name>.part` in the same directory and renamed; the order
  is: attachment and avatar copies, `messages.jsonl`, the pages, `export.json`, `index.html`,
  `viberdb-export.json` last. A repeated run removes stale `*.part` files and finishes the job.
- **Rationale**: a final name always holds a whole file; the JSON Lines file is the state, so pages
  made from it can always be rebuilt.

## R8. Members, avatars, stickers, events

- **Decision**: members of a chat from `ChatRelation` with contact names at the time of the export
  (the edge case "Group chat"), the function shared with `chats`; avatars as the backup copy finds
  them (002 FR-028, `viber::sql` avatars) or from the backup copy with `--backup`; initials when there
  is no file; a sticker - the mark and `sticker_id` (FR-018); calls, pins and service messages - a
  line without a bubble.

## R9. Output

- **Decision**: one summary record per run (FR-014): `path`, `chats`, `messages`, `files`,
  `already`, `missing`, `bytes`, `first`, `last`; progress (chat by chat) and warnings on stderr.
