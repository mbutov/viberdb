# Research: Native decryption of the account database

Phase 0 decisions of the plan. The SEE format is from the research `~/viber_restore/06-see-lab` and
`see-architecture-2026-12-22.md`, checked on Linux (27.3, 29.7), macOS (29.9.2) and Windows (29.9.2).

## R1. Page cipher

- Decision: AES-128-OFB (RustCrypto crates `aes` 0.9 and `ofb` 0.7) over the payload part of the page
  `[0, page_size - reserve)`; IV = page number (4 bytes, little-endian) + the first 12 bytes of the reserve.
  On page 1, bytes 16-23 are open in the file and after decryption are restored from the file;
  the change counter (24-27) is encrypted like the whole page, and after decryption it equals bytes 92-95.
  This is how the SEE codec works in `qsqlite.dll` Windows 21.6-27.3 and `libqsqlite.so` Linux 29.7 (static analysis,
  full decryption with `integrity_check` ok, `~/viber_restore/old-versions/encryption/see-reserve0-2026-12-23.md`):
  after XOR of the whole payload part, bytes 16-23 are XORed once more with the same stream. The conclusion of `06-see-lab`
  "16-27 are open" was a coincidence: SQLite takes the counter from the ciphertext and writes it +1.
- Rationale: the format is confirmed byte by byte in both directions (the Viber driver opens our encryption).
  RustCrypto is pure Rust, without system libraries, with hardware AES on x86_64 and arm64; the MSRV of `aes`
  0.9 = 1.89, the same as the project.
- Alternatives considered: OpenSSL (a system library, breaks the single static binary);
  the Viber driver through `viberdb-unsee` (what we are moving away from).

## R2. Key

- Decision: a key candidate is the bytes from `--key` or the hexkey of a scheme (`machine-id`, `username`).
  For `machine-id`, the id is taken as given and, if it has `{`, `}`, `-` or `/`, also without
  them: Viber for Windows removes them from MachineGuid (it does not change the case), and macOS takes `IOPlatformUUID`
  with dashes.
  The prefix `aes128:`/`aes256:` selects the length (16/32) and is dropped; without a prefix - AES-128.
  The bytes are repeated up to the key length, the extra bytes are dropped. A candidate fits if page 1 after
  decryption starts with `SQLite format 3\0`.
- Rationale: this is how the Viber driver works; on all checked databases the key is the first 16 bytes of
  the SHA256 hexkey.
- Alternatives considered: a check on several pages - not needed, a wrong key gives garbage
  already on page 1.

## R3. Cache: file format

- Decision: the account cache is a plain SQLite file `<cache>/<phone>.db` with the same page size and
  the same reserve. A decrypted page is put into the cache together with the original reserve, that is, with
  the source nonce. In the cache header, bytes 18-19 = 1 (a rollback journal instead of WAL), the change counter
  (24-27) is kept by viberdb.
- Rationale: the nonce in the reserve of a cache page is exactly the mark "from which version of the source page
  this page was made". No separate mapping table is needed; SQLite ignores the content of the
  reserve. The rollback journal mode lets the cache be opened without `-wal`/`-shm` files.
- Alternatives considered: a cache without the reserve (VACUUM) - the link of pages to the source is lost, a sync
  by pages is impossible; a separate file with nonces - an extra entity.

## R4. Syncing the cache with the live database

- Decision: the effective source page N = the last finished version from the WAL journal, otherwise
  the page of the database file. The sync reads the nonce of the effective page and compares it with the nonce of page N
  of the cache; it decrypts and writes to the cache only the pages that differ. The page count is taken from the last
  commit of the WAL journal or from the file size; the cache is truncated or grows.
- Rationale: the nonce is new on every page write (this is how SEE works), so the same nonce
  means the same page. Reading 12 bytes from each page and comparing them takes milliseconds on a
  100 MB database (the file is usually in the OS cache).
- Alternatives considered: comparing page hashes (more expensive, the same result); tracking only
  WAL frames (misses a Viber checkpoint and VACUUM).

## R5. Consistent read of the live files

- Decision: before and after the read, the size and the modification time of `viber.db` and `viber.db-wal` are compared;
  if they differ - a retry, up to 5 times; then an answer from the last consistent cache with a warning
  (Clarifications). The WAL journal is checked by salt and the checksum chain; frames up to
  the last commit of the current generation are applied.
- Rationale: the files are only read, there are no locks (constitution, I); the WAL checksums cut off
  half-written frames.
- Alternatives considered: SQLite locks on the live database - forbidden by the constitution.

## R6. Writing to the cache while readers run

- Decision: the sync runs under the account lock (`<cache>/<phone>.lock`, an exclusive OS file lock for the time of the sync);
  while it writes pages, viberdb holds an exclusive SQLite lock on the cache (a connection with
  `BEGIN EXCLUSIVE`), so readers wait (busy timeout) and do not see half of a sync. After the write,
  the change counter in the header is increased, so that readers drop their page cache.
- Rationale: readers are also viberdb (queries, `watch`, MCP); SQLite locks on Linux, macOS and
  Windows already give the needed exclusion.
- Alternatives considered: writing the changes as frames of the cache's own WAL (atomic and without waiting,
  but more complex; left for later, if the waiting turns out to be noticeable).

## R7. Failure in the middle of a sync

- Decision: before pages are written, the mark `syncing` is set in the cache metadata; after a successful
  write and `fsync`, it is cleared. A cache with the mark is fully recreated on the next run
  (FR-014).
- Rationale: a partly written page could get a new nonce with old data; a full
  rebuild is a simple and reliable way out of a rare case.

## R8. Writing a copy to a file (`decrypt -o`)

- Decision: sync the cache and copy it sequentially to a temporary file next to the target
  (0600), then rename it; the target checks follow [contracts/cli.md](./contracts/cli.md): inside the
  profile - refused even with `--force`, a directory - refused, an existing file that is not SQLite - only with `--force`.
- Rationale: one decryption path for all commands.

## R9. What is removed

- Decision: `unsee/`, the embedded helper and the `build.rs` part for it, `get-viber` and `fetch.rs`
  (with the dependencies tar, flate2, liblzma), `build-helper`, `--viber-dir`/`VIBER_DIR`, the search for
  the Viber installation and driver in `platform.rs`, `--max-age`/`VIBERDB_MAX_AGE`, the Qt build in
  `release.yml`, the helper export test. PR #79 and the levels branch #80 are closed.
- Rationale: constitution, IV and X; specification FR-010, FR-015.

## Implementation decisions (Phase 1-2, 2026-12-23)

What was clarified or done differently than in R1-R8 above.

- R1, versions: `aes` 0.9.4 (MSRV 1.89, the same as the project) and `ofb` 0.7.1 (MSRV 1.85), together with them
  `cipher` 0.5; the build is checked on Rust 1.89. The key is held as bytes, a new OFB stream is
  created for each page; `Debug` of the key shows only the algorithm.
- R1, check: the tests in `src/see.rs` compare the encryption with vectors computed by the lab
  implementation (`06-see-lab/methods/see_ofb.py`, checked against the Viber driver) on a synthetic
  key and page.
- R2: `Key::from_hex` accepts the hexkey of the schemes and `--key`; an empty key, an odd number of digits or non-digits
  give `None` (the error message - Phase 3). Each sync checks the key on page 1
  ("the key does not open the database"), so that a wrong key does not spoil the cache.
- WAL journal: a header with another magic, a wrong page size or a checksum that does not match
  is treated as an empty journal, as in SQLite; another format version or a page size that differs from the
  database is an error. Frames with `pgno` 0, another salt or a checksum that does not match end the journal.
- R3: the cache format version is 3 (1 and 2 were used by the `viberdb-unsee` copies), so old caches
  are recreated. The metadata `<phone>.db.json`: `format`, `source`, `state` (`db`, `wal`: size and
  mtime in ns), `key_scheme`, `page_size`, `reserve`, `synced` (local time), `synced_unix`,
  `syncing`. They are written through a temporary file and a rename. The cache is treated as usable only if
  its header is SQLite with the same layout and bytes 18-19 = 1; otherwise it is recreated.
- R3, cache header: besides bytes 18-19 and the change counter (24-27), viberdb writes the database size in
  pages (28-31) and "version-valid-for" (92-95) = the counter, so that SQLite trusts the size from the
  header. The cache counter is the previous one plus 1, not the Viber counter.
- R4 and R5: the changed pages are decrypted into memory inside the consistent read and are written to the
  cache only after the read is accepted as consistent. So after 5 failed reads the cache
  is not touched and is good as the "last consistent" one. If the changed pages are more than 64 MiB, the cache
  is fully recreated (a new file), so as not to hold them in memory.
- R4, no changes: if the size and mtime of the live files match the metadata, the sync reads
  nothing (`current`); if they differ but the nonces of all pages are the same (a Viber checkpoint), nothing
  is written to disk, including the metadata.
- R6: the `rusqlite` build (bundled) has no `sqlite_dbpage`, so pages are written to the cache file
  directly while a separate SQLite connection holds `BEGIN EXCLUSIVE` (it writes nothing itself and
  creates no journal). The file descriptor is opened before the connection and closed after it:
  closing any file descriptor releases all POSIX locks of the process on this file. Waiting for
  readers - up to 60 s (busy timeout).
- R7: a rebuild writes a new file next to the cache (0600) and renames it over the cache;
  `syncing` is set in the metadata before the rename and cleared after it. The leftovers of interrupted
  rebuilds (`.<phone>.db.*.part`) are removed under the account lock. A sync by pages
  sets `syncing` before pages are written.
- Test data: `tests/support/sample.rs` - without Python, shared by the unit tests (included
  in `src/main.rs` through `#[path]`) and future tests in `tests/`. The 12-byte reserve is set by
  `SQLITE_FCNTL_RESERVE_BYTES` (unsafe FFI only in tests), the WAL journal is taken from SQLite itself
  (the connection is open, the automatic checkpoint is off) and is re-encrypted frame by frame.
- Open for Phase 3: the old copy got extra indexes (`add_indexes` in
  `decrypt.rs`); they cannot be added to the cache page by page, the query speed without them must be checked on live
  profiles. A connection that holds the cache open longer than one sync (`watch`, MCP) on Unix
  keeps reading the old file after a rebuild - it must be opened again after a sync with
  `rebuilt`.

## Implementation decisions (Phase 3-6, 2026-12-23)

- Key search (T008): page 1 is read without a consistency check; if no candidate
  fits, it is read once more after 100 ms (Viber could be writing it at that moment). A wrong `--key` does not
  stop the search: the schemes are tried next. The search runs on every command, including with an
  up-to-date cache, so that a wrong key or profile does not answer from an old cache.
- `decrypt` without `-o` syncs the cache and prints its path (before, it always decrypted again); `decrypt -o`
  copies the synced cache under the account lock (no sync changes it during the copy)
  to a temporary file next to the target and renames it. The copy keeps the 12-byte reserve and the source
  nonces: for SQLite it is a normal database.
- `info` (T010): besides the contract fields - `sync_report` (the sync report, for checking SC-004 and for tests),
  `schema_version` as a number and `schema_described` as a separate field (not a string with the note "not described":
  JSON consumers need a number), `viber_version`. `decrypted` and `cached` are kept.
- FR-018 (`config.db` and other unencrypted profile files): the file and its WAL are read as bytes with the same
  size and mtime check, the finished WAL frames are applied in memory, the image is opened by SQLite in
  memory read-only (`sqlite3_deserialize`, the `serialize` feature of `rusqlite`, no new dependencies).
  No temporary files and no locks. There was no task for FR-018 in tasks.md; it was done together with
  T008-T010.
- The exit code of argument parsing is 1 (contract): `Cli::try_parse`, help and `--version` - 0. No
  command - also 1.
- The removal (T017) was done together with the move of the commands to our own decryption: the old `decrypt.rs`, the
  helper build, `--viber-dir` and `get-viber` were linked and did not build separately. `install`
  removes `viberdb-unsee` of previous versions from the data directory; `uninstall` still removes the cache
  (FR-011), including the cache of previous versions (the helper, the Viber libraries).
- `tests/smoke.rs` no longer needs an installed Viber: a local profile is enough. It works
  with a temporary cache (`XDG_CACHE_HOME`) that is removed after the test, and prints only the exit code
  and stderr on error, without history data.
- One process and a sync: the sync writes through its own descriptor of the cache file, and closing any descriptor
  releases the POSIX locks of the process. So the commands first sync the cache, then open a connection;
  `watch` opens the cache again after each sync and does not hold a connection between them. A note for
  013 is in its Assumptions.
- Indexes (a risk for T020): the old copy got the index `Events(ChatID, TimeStamp)`. In schema 69 (the live
  profile of the work machine, only the index definitions were checked) `Events` has
  `Events_ChatID_SortOrder_TimeStamp_Index (ChatID, SortOrder DESC, TimeStamp DESC)`,
  `Events_ChatID_Token_Direction_Index`, `Events_ChatID_Token_Flags_Index`,
  `Events_ChatID_ContactID_Index`: `messages` queries for one chat find the chat rows by `ChatID`,
  but SQLite does the sort by `TimeStamp, EventID` and `--since` by time over the chat rows.
  In schema 83, the `Events_*_Index` indexes are created by Viber itself on each start (research
  `schema-69-83`); their set on a live database 83 is not checked. For large chats this is a possible
  speed difference from 0.6.0 - to be measured in T020; indexes cannot be added to the cache (it is a page-by-page copy),
  we do not create side files.
- Not done here: checks on live profiles (T012, T014) and measurements (T020, T021) - separately.

## Fixes from the PR #85 review (2026-12-23)

- Lock-byte page: the page with byte 1 GiB (SQLite PENDING_BYTE, `1073741824 / page_size + 1`) is not
  read, not decrypted and not written: its nonce is zeros, in the cache it is zero (on a rebuild),
  the sync does not rewrite it (on Windows its bytes hold SQLite locks). A page past the end of the file
  that is not in the WAL is zeros, as in SQLite, and is not decrypted either. The tests move the threshold in their own
  thread (`see::TEST_PENDING_BYTE`), a real database larger than 1 GiB is not created in tests.
- Coarse mtimes: after the read, `read_consistent` reads again the WAL header and the frame right after the last
  valid one; if the header is different or this frame became valid for the same salt (the journal was appended over
  old frames without a size change), the read is repeated. The fast path without a read (size and mtime equal to the
  metadata) trusts only files changed earlier than 2 s before the time the metadata was written
  (`synced_unix`, the "racy git" rule); otherwise - a sync by nonce, which writes nothing if there are no changes.
- `syncing` is set only after `BEGIN EXCLUSIVE`. If readers did not release the cache within 5 s,
  the previous cache answers (`stale`, the reason in stderr), the cache is not marked as damaged. Readers wait for
  a sync up to 30 s (`db::open_ro`). The reason for the lag is `SyncReport::lag`: Viber was writing, the cache was being read,
  the cache could not be replaced.
- A rebuild that cannot replace the cache (Windows: another process holds it) removes the new
  file, restores the previous metadata without `syncing` and answers from the previous cache (`stale`); without a previous
  cache - an error, the metadata is removed.
- The nonces are read by a positional read of 12 bytes from the reserve of each page (`pread`, on Windows
  `seek_read`), not as whole pages.
- Leftovers: `.<phone>.db.*.part` and `.json` of interrupted syncs are removed under the account lock at the
  start of each sync. `decrypt -o` removes the temporary file on Ctrl+C: on Unix a handler of SIGINT,
  SIGTERM, SIGHUP (`libc`, only `unlink`, then the default signal), on Windows
  `SetConsoleCtrlHandler` from `windows-sys` 0.61 (it was already in the tree through `tempfile`, now a direct
  dependency for Windows). At the start, `decrypt -o` removes its own `.viberdb-*.part` files in the target directory
  older than an hour.
- `config.db`: the database size from a WAL commit is limited, as in SQLite: no more than the file length + 65536 +
  frames * page size; otherwise an error.
- The CLI test of the previous-cache warning: instead of a thread that keeps changing the mtime of `viber.db`
  (a race: on Windows CI the read got in between two changes, especially after the move to reading
  only the reserves), a cache reader in the test itself holds a transaction, and the sync answers from the previous cache
  after 5 s. The reason "Viber kept writing" is checked deterministically in `src/cache.rs` (hooks) and
  `src/live.rs`. The writer wait is 5 s (10 was proposed): there is no point in holding the user's query longer,
  and the test is shorter.
