# Data Model: Native decryption of the account database

## Live database (LiveDatabase)

- Files: `viber.db` (pages) and `viber.db-wal` (the journal, may be missing).
- Header (the open bytes of page 1): page size (16-17, 1 = 65536), reserve (20),
  write/read versions (18-19), change counter (24-27).
- State for the consistency check: the size and the modification time of both files (ns).
- Rule: only byte reads, without locks.

## Page (Page)

- Number (from 1), encrypted data `[0, size - reserve)`, reserve `[size - reserve, size)`;
  nonce = the first 12 bytes of the reserve.
- Page 1: bytes 16-23 are open (24-27, the change counter, are encrypted).
- Rule: a reserve smaller than 12 - the format is not supported (an error).

## WAL journal frame (WalFrame)

- A 24-byte header: page number, database size after commit (0 - not a commit), salt1, salt2,
  checksum; then the encrypted page.
- Rules: frames with the salt of the journal header and a matching checksum chain are applied, up to the last
  commit; for each page the last version is taken.

## Key (Key)

- Source: `--key`, the `machine-id` scheme, the `username` scheme.
- Algorithm: AES-128 (by default) or AES-256 (the `aes256:` prefix); the bytes are repeated up to the length.
- Check rule: page 1 after decryption starts with `SQLite format 3\0`.
- The key is not printed and not written to disk.

## Account cache (Cache)

- File: `<cache>/<phone>.db` (0600, directory 0700) - a plain SQLite database; each page is
  decrypted data and the original reserve (the source nonce).
- Metadata: `<cache>/<phone>.db.json` - the source path, the state of the live files at the last
  sync, the key scheme, the cache format version, the time of the last sync, the `syncing` mark.
  The metadata (including the time of the last sync) is written only if the sync changed the cache or the
  deletion log; a sync without changes (for example, after a Viber checkpoint) does not write to disk
  (013, FR-006).
- Deletion log (013): the account deletions noticed during syncs - position, time, chat, `token`,
  for whom it was deleted (`everyone`, `me`), without text; it is kept next to the cache and removed together with it;
  no more than 100 000 records and not older than 30 days, on overflow the oldest ones go.
- Lock: `<cache>/<phone>.lock` - one sync per account.
- States:

```text
none -> created (full decryption) -> current
current -> live files changed -> sync (syncing) -> current
current -> live files changed, pages the same -> current (nothing is written to disk)
sync interrupted (syncing left) -> recreated
5 failed consistent reads -> stays as before, answer with a warning
--refresh -> recreated
```

## Sync report (SyncReport)

- Total pages, rewritten, added, cut; WAL frames applied; read attempts;
  result: current / from the previous cache (a warning).
- Used for `info` and tests (SC-004), does not go to normal output.
