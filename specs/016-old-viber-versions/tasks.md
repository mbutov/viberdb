# Tasks: Old Viber versions

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md)

**Tests**: required (constitution VI): synthetic databases of every schema and format, golden outputs,
unit tests of the key and the cipher; live checks in the Windows VM.

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `llms.ru.txt`,
`AGENTS.md`, `changes.md`); before it `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, tasks.md

## Phase 2: The SID key (FR-010, US1)

- [x] T002 `base/platform.rs`: the string SID of the current user on Windows (R1), None elsewhere;
  `windows-sys` features
- [x] T003 `store/keys.rs`: the username candidates on Windows - the SID of the current user, then the
  name; `--user` takes a SID or a name; unit test with a known SID and its hexkey
- [x] T004 Docs (keys, versions, the home page sentence of #157): the SID is taken by itself; live
  check in the VM on the kept 21.6 profile updated to 29.9.2 without `--user`
  Done in #164; checked 2026-12-24: the build opens the profile without options, 0.7.0 does not.
  `--user` took a SID already (any string); no change was needed there.

## Phase 3: Calls of schema 69 (FR-011)

- [x] T005 `viber/sql.rs`: calls (`Events.Type` 1 with `Calls`) in the 27.x query; golden outputs of
  `messages` on schema 69 show the call as 83/85 do; `changes.md`

- [x] T015 The summary of `backup` and `info` of a copy count the messages of 27.x without calls
  (`viber::merge` reads `Events.Type` 0 only), 29.x with them; count calls on 27.x too, and decide
  whether the deletion marks of the copy cover calls (002 FR-022); done: calls count and get marks, `Calls` is carried over

## Phase 4: Plain and reserve-0 databases (FR-002, FR-003, FR-012, FR-013, FR-009)

- [x] T006 `store/see.rs`: the nonce for reserve < 12 (R2); unit tests with vectors from the converted
  VM database (no content: generated pages); done with vectors of the IV formula of R2
- [x] T007 `store/live.rs`: the format of the live file (plain, SEE and its reserve); `info` shows it
- [x] T008 `store/cache/`: page hashes for databases without nonces; sync by hashes; rebuild when the
  format or the reserve changes (FR-009); tests: plain database with WAL changes, conversion to SEE
- [x] T009 Golden outputs on a plain schema 69 profile and a reserve-0 profile

## Phase 5: Old schemas (FR-004, FR-008)

- [x] T010 `tests/support/history.rs`: schemas `13.9.0.2`, 18, 40, 48, 51, 59, 60, 67 (the
  differences of versions.md); golden outputs of the reading commands on each, in the formats each
  occurs in
- [x] T011 Fields an old schema lacks are empty, not made up (FR-004); `info` `schema_described`

## Phase 6: Backup of an old profile (FR-005)

- [x] T012 `viber/migrate.rs`: an old schema goes to 83 with the 69 -> 83 migration, no steps of our own
  (R5, revised); the backup keeps an old profile and follows its updates; tests on synthetic databases
- [x] T013 SC-002 in the VM: our migration against Viber's on the kept profiles of each version.
  Done 2026-12-25 with the build of #197: one backup copy updated from the kept profiles 13.9.1.10,
  18.8.0.4, 21.6.0.2, 23.9.0, 24.5.0, 25.9.0, 26.0.0, 26.8.4, 27.3.0 in turn, then from a copy of the 27.3.0
  profile that Viber 29.11 translated itself (69 -> 86, no new activation): the schema of the copy went
  13 -> 18 -> 40 -> 48 -> 51 -> 59 -> 60 -> 67 -> 69 -> 86, 105 message rows before and after the
  translation, none marked deleted, `backup --check` 0 problems; the copy shows the 95 messages the
  profile shows

## Phase 7: Live checks

- [x] T014 SC-001 in the VM: `chats` and `messages` on the kept profiles of each version
  (`viberpc-backups`), counts against Viber. Done 2026-12-25: on every kept profile (plain 13.9.1.10 ..
  27.3.0, the 29.11 translation, a new SEE profile of 21.6 with the SID key, a reserve-0 profile of 27.3,
  a re-encrypted 85) every chat reads, messages = message events + the call - the edits shown by their
  original (the edit, the delete, the file and the photo of the study each version), reactions = the
  reaction events; `contacts`, `search`, `attachments`, `export`, `backup` succeed
- [x] T015 Linux and macOS (owner 2026-12-25: install the versions and test, the whole profile saved
  before each update). Done 2026-12-25: an Ubuntu 22.04 VM (Linux 13.3.1.22 -> 18.2.0.2 -> 21.8.0.11 ->
  23.2.0.3 -> 24.9.0.3 -> 29.7.0.15) and the Mac mini (macOS 18.6.0 -> 21.6.0 -> 24.4.0 -> 24.6.0 ->
  29.9.2), one profile each activated by the owner (...851), on every version the edit, the delete for
  everyone, a file, a picture and a reaction, with a reply and a reaction from ...404; each stage kept
  (`~/viber-old/<n>-<version>`). New schemas `13.4.0.0` (Linux 13.3), `17.7.1.0` (Linux 18.2), 45 (Linux
  23.2), 52 (Linux 24.9); macOS leaves 18, 40, 51 as Windows. Every stage reads (messages = the sum of
  the chats, files found) and one backup copy per platform followed all its updates, `backup --check` 0
  problems. Open: two records of code 0 with status 135 in a community on Linux 18.2 (shown as `type0`)
