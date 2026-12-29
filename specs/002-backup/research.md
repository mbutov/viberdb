# Research: History backup

Phase 0 decisions of the plan. The owner assigned the implementation to be done without him (2026-12-23); the
decisions that the specification left to the plan are made here and marked "implementation decision".

## R1. Backup directory layout

- Decision:

  ```text
  DIR/
  |-- viberdb-backup.json        manifest (it also marks the directory as a backup directory)
  |-- README.txt                 backup description in English and Russian
  |-- .viberdb-backup.lock       run lock (FR-011), no data
  `-- <phone>/
      |-- history-<N>.db         account history, N - generation number
      |-- files/<YYYY-MM>/<YYYYMMDD-HHMMSS>_<key>[_thumb].<ext>
      |-- avatars/contact-<ContactID>-<n>.<ext>, chat-<ChatID>-<n>.<ext>
      |-- previous/history-<schema>-<YYYYMMDD-HHMMSS>.db    history before the schema migration (FR-025)
      `-- unsupported/history-<schema>-<YYYYMMDD-HHMMSS>.db profile with an unknown schema (FR-026)
  ```

  Times in names are UTC (a name does not change when the machine time zone changes, FR-020). The message
  key is `Token`; for a message without a token it is `c<ChatID>-<TimeStamp>`.
- Rationale: the history and the manifest must change together in one atomic replacement (FR-009), and the
  manifest cannot be stored inside the history: the history holds no viberdb data except the list in FR-030.
  So the history is written to a new file with the next number, and the commit point is the rename of the
  manifest that names this number. Before the commit, the previous history and manifest are intact, and the
  new files are extra (the next run or `--repair` removes them); after the commit, the previous generation is
  deleted. Extensions are kept: the files open without viberdb too.
- Alternatives considered: a fixed name `history.db` and two renames in a row - between them the history
  and the manifest disagree (violates FR-009); the manifest as a table in the history - violates FR-030; a
  whole directory per generation - the message files would have to be copied again.

## R2. Account history: what it is built from

- Decision: new history = the pages of the account cache (001), copied under the account lock
  (`cache::copy_to`), then in this copy: the Viber triggers are deleted, the viberdb tables are created, and
  the rows of the previous history are carried over (R4). The file is a plain SQLite database with the page
  size and page reserve of the source (like `decrypt -o`); the journal mode is normal (not WAL).
- Rationale: one decryption path for all commands; a copy of the cache is the fastest way to get a
  consistent profile state. The Viber triggers are deleted because during the carry-over of rows they would
  change other tables (for example, deleting an event cleans up its companion rows); the backup is not a
  Viber database, and nobody opens it with Viber.
- Alternatives considered: `VACUUM INTO` (rewrites the whole database without the reserve - slower, and the
  reserve does no harm); merging into the previous file in place (an interruption damages the previous
  backup, violates FR-009) - accepted later in another form, R12.

## R3. "The history did not change"

- Decision: the fingerprint of the profile history is SHA-256 of the nonces of all cache pages (12 bytes
  from the reserve of each page; the 001 check reads them too), the page size and the page count. The
  fingerprint is computed under the account lock. If the fingerprint and the history format version
  (`history_format`) match the manifest, the history is not rebuilt (FR-007, SC-002). The manifest gets the
  fingerprint of the copied file (before its changes), so a race with a check by another process causes an
  extra rebuild, but not a skip.
- Rationale: the nonce is new on every page write (001, R4), so equal nonces mean equal data; reading 12
  bytes per page takes milliseconds. The marks, the membership log and the carry-over depend only on the
  previous history and the profile, so without profile changes their result is the same.
- Alternatives considered: the change counter in the cache header (it is reset when the cache is deleted);
  a hash of the whole file (reading 100 MB on every run).

## R4. Carry-over of the previous history (FR-006, FR-022 - FR-024, FR-027, FR-032, FR-033)

- Decision (implementation decision): the previous history is attached to the new one (`ATTACH`) and
  compared with it.
  - Contacts of the previous history are matched to profile contacts by `MID`, otherwise by `Number`;
    without them - by the same `ContactID`, if the profile contact also has neither. Unmatched contacts are
    carried over (contacts deleted by the community cleanup stay, FR-033).
  - Chats: groups and communities - by `ChatInfo.Token`; one-to-one chats - by the matched peer (the only
    member other than the owner, in a chat without the group flag); otherwise - the same `ChatID` with the
    same kind. Unmatched chats are carried over together with their `ChatRelation` rows.
  - Messages are matched by `Token`; without a token - by chat, time and direction (as in 012 FR-003). If
    the message is in the profile, the profile row stays (edits, counters - as in the profile). If in the
    profile it became code 72 (deleted for everyone), but in the previous history it had content, the row is
    replaced with the previous one with the same profile `EventID` and gets the mark `everyone`.
  - Messages that are not in the profile are carried over. The mark `me` with the detection time goes to a
    message that the backup saw in the profile (no `ViberdbOrigin` row with `Profile = 0`, 004 FR-023), not
    earlier than the oldest profile message with a time greater than 0 (FR-024) and, in a community
    (`ChatInfo.PGType = 3`), not earlier than the oldest event left there, except pins (code 15) (FR-033).
    A profile with no messages - no marks. An already marked message keeps its mark; a code 72 stub without
    content is carried over without a new mark (nothing to lose). A message that appears in the profile
    again loses the mark `me`.
  - Reactions: those in the profile - as in the profile (FR-032); reactions of the previous history are
    carried over only if their message is carried over (it is not in the profile). 27.x - events
    `Type = 3` with the target token in `Messages.Body`; 29.x - `Reactions` rows by `MessageToken`.
  - Identifiers: a carried-over row keeps its `EventID` (`ContactID`, `ChatID`, `ReactionID`) if it is free
    in the profile; otherwise it gets a negative number (-1, -2, ...). Viber issues positive numbers
    (AUTOINCREMENT), so negative ones do not collide with them and do not change from run to run. References
    (`ChatID`, `ContactID` in messages, reactions, members, the log) are translated with the same mapping.
  - In 27.x, messages (`Events.Type = 0` with `Messages`) and their reactions are carried over; calls
    (`Type = 1`) and companion rows (`DownloadFile`, `EventsMetaData` and so on) of the previous history are
    not carried over.
- Rationale: this way the backup survives both the normal life of the profile (numbers are stable) and a
  system reinstall, after which Viber numbers contacts, chats and messages anew (FR-024): previous messages
  stay in their chats with their authors. Time 0 on some community events (observed, 29.7) must not move
  the start of the period to the year 1970, otherwise every loss would become a deletion.
- Alternatives considered: store lost messages in a separate viberdb table - then `messages` and any SQLite
  program would not see them (violates FR-022: "the row in the Viber tables is the previous one").

## R5. viberdb tables in the history (FR-023, FR-029, FR-030)

- Decision: `ViberdbDeleted(EventID, Token, Noticed, DeletedFor)`, `ViberdbOrigin(EventID, Token,
  Schema, Profile)`, `ViberdbMembers(ChatID, ContactID, Change, Noticed)`; time - ms since the epoch UTC,
  like the Viber `TimeStamp`. `ViberdbOrigin` stores only exceptions: no row - the message was seen in the
  profile and came in the history schema as Viber wrote it; a row exists - carried over by viberdb from
  schema `Schema` (migration 69 -> 83) or (004) obtained only from an added source (`Profile = 0`).
- Rationale: this way every message has an origin (FR-030), and the table does not grow by 100 000 rows for
  no reason. Description - `docs/{en,ru}/schema.md`.

## R6. Group membership log (FR-029, 008 FR-013 - FR-015)

- Decision: when the history is rebuilt, for each chat that is both in the previous history and in the
  profile, the member list of the previous history (`ChatRelation`, after contact matching) is compared with
  the profile list; new members - `joined`, missing ones - `left`, with the detection time. The first backup
  and chats that are not in the profile give no changes. The `ChatRelation` of the backup is as in the
  profile; members who left stay in the log and in `Contact`.
- Rationale: the `members` command (008) can tell current and former members apart by the log, without a
  separate table of "former members".

## R7. Message files and avatars (FR-005, FR-007, FR-016, FR-020, FR-028)

- Decision: a message file is looked up by the `attachments` rules (saved path, name in the download
  folders, MD5 and size among downloads); the thumbnail is looked up separately (`ThumbnailPath`,
  `<account>/Thumbnails`). Both are copied, each once: the key in the manifest is (message key, kind
  `file`/`thumbnail`); on a repeated run, messages whose file is already in the manifest are not looked up
  and not read. A file whose size does not match `fileInfo.FileSize` is treated as not fully downloaded. MD5
  is computed during copying and written to the manifest; the MD5 from the message (`FileHash`) does not
  have to match (not checked on live data that it equals the MD5 of the saved file for all kinds).
  Avatars: `<account>/Avatars/<Contact.DownloadID>` and `<account>/Icons/<ChatInfo.IconID>.jpg`
  (facts 2026-12-23). The key is (contact or chat, source name); if the file with the same name in the
  profile changed (size or modification time), it is copied as a new avatar, and the previous one stays.
  Avatars are looked up only for contacts and chats of the profile.
- Rationale: a repeated run without new files does not touch the profile file system, except for messages
  without a file in the backup (SC-002). Names contain no chat data (FR-020, 003 FR-006).

## R8. Atomicity, lock, space

- Decision: a run takes `DIR/.viberdb-backup.lock` (`File::try_lock`); if it is taken - exit code 1 without
  changes. First the caches of all selected accounts are checked (key error - exit code 1, the backup does
  not change), then a plan is built (which histories to rebuild, which files to copy), the free space is
  checked (`statvfs`, `GetDiskFreeSpaceExW`; needed: the cache sizes of the histories being rebuilt plus the
  previous histories plus the files plus 1 MiB), then the files are written, then the histories
  (`history-<N+1>.db` through a temporary file and a rename, `fsync`), then the manifest (temporary file,
  `fsync`, rename), and only after it the previous generations are deleted. Directories 0700, files 0600.
- Rationale: FR-009, FR-011, FR-013, FR-014. On Windows, a previous generation that a reader has open is not
  deleted - it stays as an extra file until the next run or `--repair`.

## R9. `--check` and `--repair` (FR-019)

- Decision: `--check`, under the same lock, checks the manifest, each history (`quick_check`, size and MD5
  from the manifest), each manifest file (presence, size, MD5) and extra files: everything in the account
  directories of the manifest that is not in the manifest, and the viberdb temporary files in the root of
  `DIR`. Foreign files in the root of `DIR` are not counted. Paths are relative to `DIR`, in stderr.
  `--repair` deletes extra files and copies manifest files again from the path on the machine saved in the
  manifest, if a file of the same size and MD5 is there. `--repair` does not restore a history (the marks
  would be lost from the profile): it stays a problem.
- Rationale: the manifest has the source path, so the repair does not depend on the profile and the key
  parameters.

## R10. Schema migration (FR-025, FR-026)

- Decision: supported schemas are 69, 83, 85; 83 and 85 are treated as one family (the same tables): rows
  are carried over by the intersection of columns, with no migration. Profile 83/85 and backup 69 - the
  previous history is copied to `previous/` unchanged, the working copy is migrated to 83 by our own queries
  (`src/migrate.rs`, based on the `schema-69-83` research, appendix A, in our own words; Viber SQL is not
  copied) and only then merged with the profile. Profile 69 and backup 83/85 - the cache copy is migrated to
  83 (the backup is not migrated to an older schema). Only the history tables are migrated (steps 73, 75 -
  83); steps 72 and 74 (settings, chat metadata) are not run. Messages migrated by viberdb get
  `ViberdbOrigin.Schema = 69`. A profile schema newer than the known ones (greater than 85) - the decrypted
  profile history is copied to `unsupported/`, a manifest entry is written, exit code 1; the backup history
  does not change. An unknown older schema, or no `Versions` table while the backup has it - exit code 1
  without writing.
- Rationale: FR-026 and owner decision 2026-12-22 (history in the latest schema).
- Alternatives considered: migrating by the Viber steps - forbidden (014 FR-010).

## R11. Reading the backup (`--backup DIR`, FR-003, FR-004, FR-031)

- Decision: `--backup DIR` reads the manifest, selects an account (`--account`, otherwise the one marked as
  default, otherwise the first) and opens its history read-only. Message records - as from the profile plus
  `deleted_in_viber` and `deleted_for` on marked ones. `attachments` and `messages --files` take files only
  from the backup manifest (paths inside the backup). `info` prints the manifest data and the history
  counters of the selected account. `decrypt`, `watch`, `events` with `--backup`, and `backup` with
  `--backup` or `--plain` - exit code 1. `--backup` and `--plain` together - exit code 1.

## R12. The history updated in place (2026-12-29, #288)

- Decision: when the current history can take the update, only the rows that changed are written into it. The
  next history is built as in R2 - R6, but in memory: a copy of the cache (`cache::in_memory`), the previous
  history attached and merged. Then, for each table, the rows of the current file that differ by rowid are
  deleted and the missing ones inserted, in one transaction (rollback journal, `secure_delete`). The number of
  the generation stays, the size and the MD5 in the manifest change.
- A new generation is still written for: the first history, another schema, `history_format` or chat filter,
  `--add`, messages the owner deleted that leave the copy (020), a history whose size or MD5 is not as the
  manifest says (damaged pages would get a new MD5), other tables or indexes, a cache above 512 MiB, a reader
  that holds the file for more than 5 s, any error of the update (it is rolled back).
- The mark `<phone>/.history-update` (the name of the history file) is written and flushed before the first
  write and removed after the manifest is saved. Killed inside the transaction: SQLite rolls the file back by
  its journal at the next opening for writing; a reader of `--backup` cannot do that read-only, so with the
  mark present it first opens the file for writing under the lock of `DIR`. Killed after the transaction: the
  history is the new one, the manifest the previous one; the next run (or `--check --repair`) runs
  `quick_check`, records the size, the MD5 and the counts, and clears the fingerprints, so the profile is
  compared again. `--check` reports an interrupted update as a problem.
- Rationale: on the work computer (175 000 messages, a history of 96 MB) an update wrote 96 MB, about 90 times
  a day; in place it writes 128 - 256 KB of pages (and as much of the journal), and the rows of all tables are
  those of a new generation (compared on copies of that backup). It takes about the same time and about 180 MB
  of memory for 3 s instead of 80 MB.
- What does not reach the file at all: `content` leaves out the counters of comments under a post
  (`desktop_info` in Info) and the contacts that no message, reaction or member names and that have neither a
  name in the address book nor a phone; Viber changes both on its own.
- `content` is the sum of the hashes of the rows, read in no order (2026-12-29): sorting every message by its id spilled
  74 MB into temporary files of SQLite at every look at a changed profile, more than the update itself writes. One
  update of 180 000 messages: 2.0 s of the processor instead of 2.9, nothing written but the changed pages.
- A program that copies `DIR` while an update runs may catch the history half written (before, it could catch a
  manifest without its file); `--check` on the result tells.
- Alternatives considered: building the next history in a file and copying the differences (writes the 96 MB
  elsewhere); a base and a file of changes (every reader would have to join them); reflinks (btrfs, XFS and
  APFS only).

## Implementation decisions (2026-12-23)

What was clarified or done differently from R1 - R11 above.

- Phases 6 - 8 of tasks.md (marks, membership log, reactions) are done together in `src/history.rs`: they
  share one matching of contacts, chats and messages.
- The backup directory marker: on the first run the manifest (still without accounts) is written right after
  the caches of all accounts are checked, so an interrupted first run leaves a backup directory, not a
  "foreign non-empty directory". A directory that holds only `.viberdb-backup.lock` is treated as empty.
  `DIR` gets mode 0700 on the first run; if the mode cannot be changed (the directory belongs to someone
  else), this is a warning, not an error.
- Without profile changes the manifest is not rewritten, so `updated` is the time of the last change of the
  backup, not of the last run; `state` in the summary is the check time of this run. `bytes` - files and
  histories, without the manifest and README.
- The manifest stores the source path of each file on the machine (`source`): `--repair` copies again from
  it without opening the profile. The path may contain a file name from a chat; the manifest is accessible
  only to the owner, like the backup itself.
- Files: both the message file and the thumbnail are copied (keys `file` and `thumbnail`); for a message
  whose file is already in the manifest, nothing is looked up. Only a message file with `PayloadPath` or
  `fileInfo.FileName` that is not found on the machine, or has a size other than `FileSize`, counts as
  missing (`missing_files`). Files of carried-over messages (not in the profile) are not looked up: they are
  in the backup if they were copied while the message was in the profile.
- Avatars: name `avatars/contact-<ContactID>-<n>.<ext>` (`.jpg` if the source has no extension); a new file -
  when the source name, size or modification time differs. The source identifier (`DownloadID`, `IconID`)
  is checked: only letters, digits, `-`, `_`, `.`, not starting with a dot.
- Carry-over: the Viber indexes stay, the triggers are deleted. If on a live database inserting a
  carried-over row violates a Viber unique index, the run ends with exit code 1 and the backup does not
  change - to be checked on live profiles (T033). Edits (events with `Info.edit`) are carried over as
  messages. A chat that is not in the profile after a reinstall is carried over; its messages within the
  profile period get `me` - this is the literal FR-024 ("the history did not load").
- The membership log is kept for all profile chats, including one-to-one chats (their membership almost
  never changes).
- Schema migration: views and triggers are deleted; missing service tables and columns (`Calls`,
  `LikeRelation`, `DownloadFile`, ...) are created empty, so that the migration also works on a stripped-down
  database. `Reactions` has no foreign key to `Contact` (foreign keys are off anyway). Profile older than the
  backup (69 vs 83): the cache copy is migrated, the `Events` and `Reactions` indexes are taken from the
  previous history. 83 after 85: the rows of the previous history are added to the history `Versions`, the
  schema stays 85.
- Unknown new schema: the profile history is saved once per profile state (fingerprint in the manifest,
  `unsupported[].fingerprint`); the files of this account are not copied in such a run.
- `--check` and `--repair` take the same lock as `backup`: while `backup` runs, they end with exit code 1
  instead of seeing its files as extra. The history is checked by size, MD5 and `quick_check`; `--repair`
  does not restore it.
- With `--backup`, the fields `payload_path` and `thumbnail_path` of the records stay Viber paths;
  `local_path` (`messages --files`) and `path` in `attachments` point inside the backup.
- The code of the feature is the directory module `src/backup/` (the coordinator's request: splitting the
  code by layers is ahead); the `backup` functions return records for stdout and lines for stderr, and
  `main.rs` prints them. The exception is the warning "the data may lag behind" during the cache check:
  `decrypt_in` (001) prints it, as for all commands.
- Windows: `fsync` of the history file goes through a handle opened for writing (otherwise
  FlushFileBuffers refuses).
- Foreign keys: the SQLite built into `rusqlite` turns them on by default, and Viber declares them but works
  without them. During the migration 69 -> 83, `DROP TABLE Events` failed on `DownloadFile` records that
  refer to events (there are 19527 of them on the work machine copy; live check 2026-12-23: "FOREIGN KEY
  constraint failed"), and cascades could silently delete rows. The connections that build and migrate the
  history turn foreign keys off (`PRAGMA foreign_keys = OFF`).
- Contacts: in the Viber schema `MID`, `EncryptedMID` and `Number` are each unique on their own, so a
  contact of the previous history is the same person if any of them matches (in this order); a unique value
  of a carried-over contact that the profile has already given to another contact (for example, an empty
  `Number`) is not carried over (NULL). The live check found a collision on `EncryptedMID`.
- Live check 2026-12-23 (laptop, Viber 29.7, schema 83; a backup of the same account from the work machine,
  27.3, schema 69 - a different installation, different numbering): exit code 0 in 117 s; schema 83 in the
  manifest, `previous/` matches the previous history byte for byte; `integrity_check` ok, 0 foreign key
  violations; events in the backup 130974 vs 130674 in the profile (300 carried over, of them 235 with the
  mark `me`: 189 in 5 communities, 40 in 5 one-to-one chats, 6 in 6 groups; 65 without a mark - outside the
  period or community cleanup); reactions 1913 = 1913; negative numbers on 107 events and 26 contacts;
  membership log: 1 joined, 1 left; `chats --all` of the backup and the profile: 298 = 298 chats, 0
  differences in names and message counts, 0 extra; `backup --check` - exit code 0.
- After the merge of 013: `watch` and `events` (including `events --wait`) with `--backup` end with exit
  code 1 (002 FR-004, 013 FR-024); `events --wait` with `--plain` still answers at once. The backup does not
  use the 013 deletion log (`<cache>/<phone>.deleted.db`): it sets the "deleted in Viber" marks itself by
  comparing the previous history with the profile; `uninstall` deletes the log together with the cache and
  does not touch backup directories.
- Not done automatically: SC-002 (measurement on a 100 MB database and 20 000 files), SC-005 (20 random
  interruptions) - the tests check one interruption before the commit and a repeated run after it; the
  behavior on live profiles (quickstart.md) is up to the owner.
