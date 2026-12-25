# Research: Old Viber versions

## R1. The SID of the current Windows user

- **Decision**: `OpenProcessToken` + `GetTokenInformation(TokenUser)` + `ConvertSidToStringSidW`
  through `windows-sys` in `base/platform.rs` (the only place with `unsafe`); the username scheme on
  Windows tries the SID of the current user, and `--user` takes a SID (`S-1-5-...`) or a name.
- **Rationale**: the key of a profile made by Windows Viber 21.6-26.0 is hex(`aes128:` + the reversed
  string SID); the profile keeps it after updates to 27.3 and 29.9.2 (checked 2026-12-24, #153), so
  current Windows users of that period need it without an option. The API gives the same string as
  `whoami /user` without starting a program (constitution IV).
- **Alternatives**: `whoami /user` - a program of the OS; the environment - Windows has no SID in it.

## R2. Telling the formats apart (FR-003, FR-012)

- **Decision**: page 1 starting with `SQLite format 3` is plain; else SEE, with the reserve read from
  byte 20 (open in SEE too). Reserve 12: nonce from the reserve; reserve < 12: the first `reserve`
  bytes, zero-padded to 12 (reserve 0: 12 zero bytes).
- **Rationale**: research 2026-12-23 (`encryption/see-reserve0-2026-12-23.md` of the study): Viber
  converts an open database with reserve 0 and the same cipher.

## R3. The cache without nonces (FR-013)

- **Decision**: the cache keeps a hash (64-bit, fast) per page for databases without nonces; a sync
  compares the hashes of the pages of the live file and the WAL frames; a change of the format or of
  the reserve (byte 20, the plain header) rebuilds the cache (FR-009).
- **Rationale**: the nonce is what 001 compares now; a plain or reserve-0 page has none, its bytes are
  the only sign of a change. Hashing all pages of a 100 MB file costs about 0.1 s, below a decryption.
- **Alternatives**: the change counter of page 1 - it does not say which pages changed.

## R4. Calls of schema 69 (FR-011)

- **Decision**: the 27.x query of messages also takes `Events.Type` 1 joined with `Calls`, as a record
  of type `call` with the fields 83/85 give (duration where the schema has it).
- **Rationale**: the same history prints the same records on 27.x and 29.x (005 FR-017).

## R5. Migration of old schemas in the backup (FR-005)

- **Decision (revised 2026-12-25, approved by the owner 2026-12-25)**: no steps of our own before 69. The
  history tables of `13.9.0.2` .. 69 are the same, and the columns that differ (`Contact.ViberContact`,
  `EncryptedNumber`, `VID`, `Messages.SelfReaction`, `PrevSelfReaction`, the five columns of
  `Versions` in 13.9) are not read; the backup keeps an old history in its own schema (one family with
  69, `schema::family`) and, when the profile reaches 29.x, translates it with the 69 -> 83 migration,
  which adds the missing columns and turns `Versions` of 13.9 into two columns. Viber's steps 13.9 ..
  69 also fix data and delete rows (step 14.0, 16.1, 17.5.1.23, 38, 39, 54-58, 67, 69); the backup does
  not repeat them: a row Viber's own upgrade dropped stays in the copy, marked deleted in Viber, which
  is what a backup is for. SC-002 is then: every row both have is the same, and the rows only the copy
  has are those Viber's steps deleted.
- **First decision**: own steps from each old schema to 69 (the differences of `docs/en/versions.md`), then
  the existing 69 -> 83 migration; checked against the result of Viber's own upgrade on the kept
  profiles of each version (SC-002).
- **Rationale**: the steps of Viber are known (study of 2026-12-23), but their SQL stays out of the
  repository; the differences are small (columns, tables, triggers) and data changes up to 18 only.
