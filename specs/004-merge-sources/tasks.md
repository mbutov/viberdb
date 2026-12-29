# Tasks: One history from several sources

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md)

**Tests**: required (constitution VI): every merge rule of the spec has a synthetic case in
`tests/backup.rs` or `src/backup/history/tests.rs`; golden summaries; no real history.

Each phase is a PR with the documentation (`docs/en`, `docs/ru`, `llms.txt`, `llms.ru.txt`,
`AGENTS.md`, `changes.md`); before it `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`VIBERDB_NO_SMOKE=1 cargo test`.

## Phase 1: Plan

- [x] T001 plan.md, research.md, tasks.md

## Phase 2: US1 - an old backup copy and the profile (P1)

- [x] T002 `cmd/backup.rs`: `--add SOURCE...` (repeatable); the run updates from the profile first,
  then merges each source; the summary has a row per source
  Done with `added_messages` in the row of the account instead of a row per source.
- [x] T003 `backup/sources.rs`: recognize a backup copy (R3); its accounts and their histories
- [x] T004 `backup/history/merge.rs`: the mode "source" (R1): no deletion marks for absence (FR-007),
  carried messages with origin 0 (FR-023); later profile updates never mark them (002 FR-024)
- [x] T005 FR-015: a source with the same fingerprint is skipped; adding it again changes nothing
- [x] T006 Tests: old copy + profile after a reinstall (US1 scenarios), a source message the profile
  never had, the same source twice

## Phase 3: Content rules

- [x] T007 Which version wins (R2) with unit tests for FR-008, FR-009
  A message the history saw in the profile is never changed by a source (R2). A message only sources had
  takes the content of a source with a later edit (the latest edit event naming its token; edited beats
  unedited, a tie keeps the history), and stays one no profile showed (2026-12-25, `Judge::later_edit` in
  `merge.rs`, `viber::merge::edit_times`; test `a_later_edit_of_a_source_wins_on_a_message_only_sources_had`).
- [x] T008 Content for deleted-for-everyone and marked messages from a source (FR-009); the mark stays
- [x] T009 Times (FR-010): the first time stays, a difference over a minute warns with the token
- [x] T010 Reactions (FR-026)
  Done 2026-12-25 with T008, T009: `Fate::KeptMarked` (the mark of a source on a row the history keeps,
  the earliest time), `Merged::apart` (a line on stderr per message), reactions of carried messages only;
  unit tests on 27.x and 29.x. The mark time of a deletion a source shows without a mark of its own is
  the time of the run (the state time of the source is not known in the merge).

## Phase 4: Kinds of sources

- [x] T011 A profile copy as a source: its cache synced with its `machine-id` / the global options
  (FR-018)
- [x] T012 A plain SQLite file as a source (one account)
- [x] T013 Schemas that differ (R4); accounts that differ (FR-004); no profile on the machine (FR-024)
  An older source schema is translated, a newer one takes the history up (until 2026-12-25 refused, see
  T017); a source account is merged only into the
  same account; an account the profile lacks gets a history from the sources alone (`only_sources.rs`,
  every message not seen in a profile), the same sources again write nothing; without a profile `--add`
  adds the sources with a warning, `backup DIR` alone still fails (2026-12-25).

## Phase 5: Files and avatars

- [x] T014 Files of source messages by the `attachments` rules, stored once by md5 (FR-011)
  The files and thumbnails a source backup copy has are copied from it under the same relative name
  (`plan_source_files`); those of a profile copy are found by the `attachments` rules in its downloads and
  thumbnails (`Source::ProfileCopy`, `plan_profile_source_files`, 2026-12-25); accounts only the sources
  have get them too (`only_sources::copy_files`). A plain file has no files. Test
  `files_a_profile_copy_has_come_from_it`.
- [x] T015 Avatars from sources (FR-025); the membership log of a source backup
  The journal of members of a source goes in without repeats (the same member, chat, change and time).
  Avatars (2026-12-25): the key of an avatar is the id of a contact or chat on one machine, but its file
  name is the id Viber downloaded the picture by, the same everywhere: an avatar of a contact or chat of
  the profile that the copy lacks is taken from a profile copy (`Avatars`, `Icons`) or from the stored
  avatars of a backup copy by that name (`plan_source_avatars`). An account only the sources have gets no
  avatars (no profile names its contacts here).

- [x] T018 A contact both histories have gets the fields only the other one has (FR-027, 2026-12-27)
  `viber::merge::fill_contacts` after the rows are carried: `Name`, `ClientName`, `Number`, `MID`,
  `EncryptedMID` empty in the history take the value of the contact found in the other one; a unique key
  another contact has stays empty. Test `a_contact_gets_what_only_the_other_history_knows_of_it`. Live
  case: on the laptop a direct chat (8 messages) showed "Unknown": its partner had a number and a MID but
  no name; the work computer's copy had the partner's `ClientName`, the merge kept the empty one.
  Checked on the laptop (temporary copies, removed): its backup copy + `--add` the work computer's copy:
  3 `ClientName`, 1 `MID`, 2 `EncryptedMID` filled in contacts the copy had, no filled field changed, the
  chat shows the name now; `backup --check` clean.

- [x] T019 A direct chat its keys do not find is found by its messages (FR-006, 2026-12-27)
  `merge::by_tokens`: an old chat whose messages (by token) are in exactly one chat of the history is that
  chat, of the same kind; its person, carried over as a contact of its own until now, becomes the person of
  that chat (and gets the fields of FR-027). Test `a_direct_chat_known_by_another_key_is_found_by_its_messages`.
  Live: a fresh copy of the work profile + `--add` the old `.ViberPC.bak`: chats only the old copy has
  74 -> 73 (the 14 messages of the split chat are in the chat of the profile now), contacts carried over
  187 -> 183, every message kept (183 486). A copy split before stays split: the messages of the second
  chat are only there.

## Phase 6: Documentation and live checks

- [x] T016 Docs (en, ru): `backup --add`, what a source may be, the rules in short; `llms.txt`,
  `llms.ru.txt`, `AGENTS.md`, `changes.md`
- [x] T017 Live (owner): a backup of the work computer + `--add` a copy of the laptop profile (one
  number): common messages once, messages of one machine added, no deletion marks from the laptop
  Done 2026-12-25 on the work computer (Viber 27.3, schema 69, 131 152 events) and a copy of the laptop
  profile (29.7, schema 83, 130 866 events), one number: 129 936 messages common, 1 216 events of the work
  computer only (336 messages, 880 likes), 930 of the laptop only. A copy in 69 refused the laptop as a
  newer source, against the edge case of spec.md (fixed here: the copy goes up to 83, the history before
  kept in `previous/`). Both ways now give 131 202 messages, each token once, every message of both;
  deletion marks 59 before and after (none for an absence); the likes of the work computer, all on common
  messages, stay as the profile has them (FR-026), the 181 reactions of the 930 messages of the laptop come
  with them; `backup --check` clean; the next run from the 27.3 profile writes nothing.
- [x] T018 A like of 27.x carried over came without its row of `LikeRelation` (`viber::merge::link_likes`): Viber,
  when the history was put back into it, and the translation to 83 lost it. Copies made before get the rows at
  the next update that writes. Found 2026-12-29 on the owner's copy (7 499 likes of a source)
- [x] T019 The side tables of FR-028 are carried over (`viber::merge::carried`, `carry_metadata`), with negative
  rowids, so that a new row of the profile moves none of them and an update in place writes only what changed.
  Found 2026-12-29 when the owner's histories were put back into Viber
- [x] T020 FR-028 for what older versions brought: `fill_sides`, and the end of the fingerprint of a source
  (`backup/plan.rs`, `TAKES`), so that a source merged when less was taken is merged once more
