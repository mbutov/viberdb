# Research: One history from several sources

## R1. A source is merged like the previous history, in another mode

- **Decision**: the merge of 002 already joins two histories: the profile (`main`, the page copy of the
  cache) and the previous history (`old`): it maps contacts and chats (`sides.rs`), decides the fate
  of each previous message (`merge.rs`) and carries the rows the profile lacks (`carry.rs`). An added
  source is attached as `old` after the profile step, with a mode "source": absence from the source
  means nothing (FR-007); a message the source has and the copy lacks is carried with
  `ViberdbOrigin.Profile = 0` (FR-023); a message both have keeps the row of the copy, except the
  content rules of R2.
- **Rationale**: the mapping by token, phone and MID and the carrying of rows with their related rows
  (Messages, reactions, likes, Calls) are the hard part and are tested; a second implementation would
  drift (principle X).
- **Alternatives**: a merge of records (JSON) - loses the tables viberdb does not read (002 keeps the
  whole Viber database).

## R2. Which content wins (FR-008, FR-009, FR-026)

- **Decision**: for one message (same key): content beats no content (deleted for everyone, marked
  deleted); an edited version beats an unedited one; of two edited ones the later edit; on a tie the
  copy (what the profile showed) wins. Reactions: from the profile when the copy saw the message there,
  else from the source. A message the copy saw in the profile is never changed by a source except to
  restore content Viber erased.
- **Rationale**: the spec's rules, ordered so that one comparison function decides (unit-tested).

## R3. Kinds of sources (FR-002, FR-018)

- **Decision**: a directory with `manifest.json` is a backup copy (its histories as they are, the
  newest of each account); a directory with `config.db` and account directories is a profile copy (its
  cache is synced with the key of its `machine-id` file or the global options, as `--profile`); a file
  with the SQLite header is a plain copy (one account: `--account` or the owner found in it).
- **Rationale**: these are the three forms the spec names; each is recognized by a file it must have.

## R4. Schemas that differ

- **Decision**: a source of an older schema is migrated into a temporary copy (as 002 FR-026 does for
  the previous history); a source of a newer schema than the copy migrates the copy first (the history
  never goes to an older schema).

## R5. Files and avatars (FR-011, FR-025)

- **Decision**: the files of a source message are found by the rules of `attachments` (profile copy:
  its downloads; backup copy: its manifest); a file whose md5 the copy already has is not stored again,
  the message points to the stored one; avatars the same way.

## R6. What the manifest records

- **Decision**: each added source with its kind, path, the time of the run and a fingerprint (size and
  mtime of its database files); the same fingerprint again skips the source (FR-015).
