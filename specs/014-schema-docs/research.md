# Research: Viber database schema documentation for `sql` queries

Decisions of the agent of 2026-12-23 are marked (A) and recorded in the Clarifications of the spec as
"agent decision 2026-12-23, for the owner to review".

Sources: the owner's research outside the repository (`~/viber_restore`: the schemas of Windows
13.9.1.10-27.3.0 installed over one profile, the steps of the schema reconstructed from the binaries
of Windows 18.8-27.3 and Linux 27.3 and 29.7, the transition 69 -> 83 checked on the laptop backup,
the facts of the live profiles of 2026-12-23). Only their conclusions come into the repository, in our
own words (FR-010); no SQL of Viber, no names, phones, texts or tokens (FR-009).

## R1. Four pages instead of one (A)

- Decision: `schema.md` (the tables), `codes.md` (the codes), `queries.md` (the samples),
  `versions.md` (the versions, the old schemas and the transitions), each in `docs/en` and `docs/ru`
  with the same headings. The Assumptions of the spec allow the split when the page gets large; with
  11 schemas and their transitions one page would be well over 600 lines.
- `schema.md` keeps its title "Viber Desktop database" and the heading "viberdb tables in a backup
  copy" (`index.md` links to it); the sections on Info JSON and on the codes move to `codes.md`, the
  transition 69 -> 83 to `versions.md`.
- The site gets the pages in this order: Database, Codes, Queries, Viber versions.

## R2. `viberdb docs schema` (FR-007)

- Decision: `docs` takes an optional positional TOPIC with the only value `schema`; `docs schema`
  prints the four pages of R1 (English, as `llms-full.txt`). `--full` and `--section` stay; TOPIC
  conflicts with them. The MCP tool `docs` gets the parameter `topic` from the same clap `Params`
  (011 FR-022), with no code of its own.
- `build.rs` writes `schema.txt` (the four pages) next to `llms-full.txt`; `llms-full.txt` gets the
  three new pages too.
- The Russian pages are on the site; the binary carries the English text, as it does for the rest of
  the documentation (the bundled Russian text is a question of its own, not of this feature).

## R3. The form of a sample and its test (FR-004, FR-005)

- Decision: each sample in `queries.md` is a heading `### N. <task>`, a sentence of the task, one or
  more SQL blocks and the description of the result columns. The first line of a block names the
  schemas it is for: `-- schemas 69, 83, 85`, `-- schema 69`, `-- schemas 83, 85`.
- `tests/samples.rs` reads the samples from `docs/en/queries.md`, checks that every schema of 69, 83,
  85 has exactly one block in each sample, runs the block through `viberdb --plain <db> --format tsv
  sql` on the synthetic history of that schema and compares the output with
  `tests/golden/samples/<N>.tsv`. The file is the same for all schemas: the synthetic history is the
  same history in each schema, so a sample must give the same answer on each.
  `VIBERDB_BLESS=1` writes the files, as in `tests/golden.rs`.
- The same test checks that `docs/ru/queries.md` has the same SQL blocks in the same order: the
  queries are not translated.
- Samples with a parameter (a chat, a period, a message) use the values of the synthetic history and
  say where an agent gets its own value (`viberdb chats`, `messages --format json`).
- The local time: the samples use `datetime(TimeStamp / 1000, 'unixepoch', 'localtime')`; the test
  runs with `TZ=UTC` and is Unix only (Windows does not read `TZ`), as `tests/golden.rs`.

## R4. The synthetic history of the samples (FR-005)

- The history of `tests/support/history.rs` has only the columns viberdb reads. The samples read more:
  calls (`Events.Type` 1 with `Calls` in 69, `Duration` and `Info.desktop_info` in 83, 85), likes
  (`LikeRelation`, `Messages.PGIsLiked`, `Reactions.ReactionType`), member roles
  (`ChatRelation.PGRole`), the reply quote (`Info.quote`).
- Decision: `history::samples_sql(schema)` adds them on top of the history, in the real names and
  kinds of the tables (an own description of the columns, not SQL of Viber), only for the samples
  test; the golden outputs of the commands do not change. In 69 the call of the history (message 17,
  code 80, which 69 does not have) becomes what 69 keeps: an event of `Type` 1 with a `Calls` row.

## R5. Code 66 (Edge Cases, 008 FR-009) (A for 67 and 69)

- Facts (live profiles 2026-12-23): 66 is the group service message "the author added a member"
  (`Body` is the member id, MID); 67 - several members added (one case); 69 - an admin removed a
  member; 77 - a member left. viberdb printed 66 as `deleted` and `--deleted` found it: the same
  misreading as in the documentation.
- Decision: 66, 67 and 69 print as `service`, like 77; `deleted` is only 72 (`--deleted`,
  `--type deleted`); 65 stays `type65` (unknown). Which member and what happened is for `members
  --history` of 008, not for the message record. The constant `DELETED_BY_ADMIN` goes.
- The synthetic message 7 (code 66) keeps its code; its records change from `deleted` to `service`,
  and it leaves the outputs of `--deleted` (golden outputs, explained in the PR).

## R6. `info` and the described schemas (FR-008, 016 Key Entities)

- `info` already has `schema_version`, `schema_described` and `viber_version` (001, checked live
  2026-12-23).
- The schema of Viber 13.9 is the string `13.9.0.2` (a string step of Viber, not `N.0.0.0`):
  `schema::version` read it as 13. Decision: `schema::version` gives a number only for a row
  `N.0.0.0` (or `N`); `info` shows a string schema as the string (`"schema_version": "13.9.0.2"`); the
  backup copy, which compares numbers, gets none for it (reading the old schemas is 016).
- `schema_described` is true for the schemas `versions.md` describes: `13.9.0.2`, 18, 40, 48, 51,
  59, 60, 67, 69, 83, 85. A schema between them (a release that stopped at, say, 45) is not
  described as such: its tables are those of the transitions around it, and `info` says false.
- `schema_described` is the mark "not described" of FR-008: false means the documentation does not
  describe the schema and the samples may not fit.

## R7. The test of the codes (FR-006)

- Decision: a unit test in `src/viber/codes.rs` reads `docs/en/codes.md` and `docs/ru/codes.md`
  (`include_str!`) and checks that each code `message_type` names (0..=100) has a row `| <code> |`
  with the word in backticks in the table of message types, and that the other codes viberdb uses in
  its queries are in their tables: `Events.Type` 0 and 3, `ChatInfo.Flags` 4, `ChatInfo.PGType` 3, the
  bit 0x800000 of the message flag, the client flag 4, the key `generalFwdInfo`.
- Why in `src/viber/`: the codes are its constants; the test sees them without making them public.

## R8. The source of a code (FR-003)

- Each row of `codes.md` has a column "Source": `seen` with the platforms and versions (for example
  "seen: Linux 27.3, 29.7; Windows 13.9-29.9.2"), `binary` (from the Viber binary, not checked on
  data) or `unknown` (seen, meaning not known), in Russian "видели", "бинарник", "неизвестно".
- The facts come from the owner's profiles (Linux 27.3 and 29.7, macOS and Windows 29.9.2), the
  Windows 13.9-27.3 research profile and the binaries; confidence lower than "seen" is said in words.

## R9. The transitions (016 FR-006, 014 FR-002)

- Every transition between neighbouring described schemas: `13.9.0.2` -> 18, 18 -> 40, 40 -> 48,
  48 -> 51, 51 -> 59, 59 -> 60, 60 -> 67, 67 -> 69, 69 -> 83, 83 -> 85; for each the steps it runs,
  the tables, columns and indexes it changes, the data it moves and what Viber drops.
- The 145 string steps `3.1.0.0`-`17.7.1.0` of Viber: from `13.9.0.2` on only `13.9.0.3`-`17.7.1.0`
  run; they are one transition `13.9.0.2` -> 18, summed up by what they change. The steps before
  `13.9.0.2` (Viber older than 13.9) are not described: no such version can be installed and checked
  (016 FR-001), so their schemas are not supported.
- 83 -> 85: the steps 84 and 85 of Viber 29.9 were not taken from its binary; a profile created by
  29.9.2 has the tables of 83. The transition is described as such, with "unknown" for what the steps
  change.
- The steps are the same in every version of Viber (except steps emptied later), so a schema is the
  same whichever Viber made it: the page says it once.
- Indexes and triggers that Viber creates at start, not in a step, are named where they appear.

## R10. Supported versions (016 FR-007, constitution VIII)

- Decision: `versions.md` starts with a table: Viber version, platform, the schema it leaves, the file
  format (plain SQLite or SEE), and whether viberdb reads it now. Read: Linux 27.3 (69), Linux 29.7
  (83), macOS 29.9.2 (the tables of 83; its schema number was not recorded), Windows
  29.9.2 (85). Described, not read yet: Windows 13.9.1.10,
  18.8, 21.6, 23.9, 24.5, 25.9, 26.0, 26.8.4, 27.3 (their reading is 016).
- The page says the format depends on the profile, not only on the version (016 Clarifications).
