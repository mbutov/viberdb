# Implementation Plan: Search in chats and contacts

**Branch**: `005-search` (each step is a branch and a PR of its own) | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

`search` gets filters (`--from`, `--type`, `--kind`, `--deleted`), works without a text when a filter
is given, finds whole words (`--word`), regular expressions (`--regex`), word forms (`--forms`) and
words with typos (`--fuzzy`), shows the messages around a match (`--context*`), a summary by chat
(`--summary --by chat`), the order `--oldest` and the number of all matches on stderr. `chats --grep`
and `contacts --grep` compare phones by their last 9 digits and names without case and with "ё" = "е",
find groups by their members and tell what a row matched by (`match`). Message records of every
command get `forwarded`; the phones of people outside the owner's address book are shown only with
`--phones`; `messages`, `search` and `attachments` take `--deleted`. The decisions are in
[research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: new - `regex` (R4: regular expressions in linear time, without
backreferences and lookaround, SC-003) and `rust-stemmers` (R5: Snowball for Russian and English,
FR-015); the others stay.

**Storage**: the decrypted copy in the cache, `--plain`, `--backup` - read only.

**Testing**: `cargo test`; synthetic histories of schemas 69, 83, 85 (`tests/support/history.rs`),
golden outputs in `tests/golden/` in three formats; unit tests of matching (`src/history/search.rs`,
`src/history/phone.rs`); live profiles - tasks for the owner in [tasks.md](./tasks.md).

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, one binary.

**Performance Goals**: `search` with any filters and pattern - up to 1 s on a 100 MB database with a
current cache (SC-002); any regular expression - up to 3 s (SC-003).

**Constraints**: read only; the tables and codes of Viber are known only in `src/viber/`; functions up
to 60 lines, cognitive complexity up to 15, files up to about 500 lines; no new `#[expect]` for size.

**Scale/Scope**: databases of hundreds of MB, hundreds of thousands of messages; one account a query.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | search reads the copy; nothing new is written |
| II. Privacy | phones of people outside the address book only with `--phones` (FR-019); `--summary` has no texts (SC-006); no network |
| III. Data, not instructions | found text is printed as data; the documentation for agents repeats the rule |
| IV. One binary | two pure Rust dependencies, no programs or libraries of the OS (R4, R5) |
| V. Output | every new field and option in text, TSV, JSON Lines; changed fields go to `changes.md` of 0.7.0 |
| VI. Testability | golden outputs on schemas 69, 83, 85; the same output on 27.x and 29.x (FR-017, SC-005) |
| VII. Care for the machine | no background processes, no writes; regular expressions without exponential backtracking |
| X. Simplicity | dependencies only where an own implementation would be a project of its own (R4, R5); the rest is own code |

No violations. The new dependencies are justified in research.md (R4, R5).

## Project Structure

### Documentation (this feature)

```text
specs/005-search/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- contracts/cli.md
`-- tasks.md
```

### Source Code (repository root)

```text
src/
|-- viber/codes.rs      # type names -> codes (--type), the bits of a forward
|-- viber/sql.rs        # flag columns in the normalized subquery; the condition of types
|-- viber/schema.rs     # Layout: whether Flag/MessageFlag/ClientFlag exist
|-- history/fold.rs     # new: folding for comparison (case, ё/е, isolation marks)
|-- history/phone.rs    # new: comparison of phones (R2)
|-- history/search.rs   # matching: substring, words, regex, forms, fuzzy; the match field
|-- history/stem.rs     # new: word forms over rust-stemmers, Levenshtein
|-- history/message.rs  # Query: author, types, deleted, matcher; forwarded
|-- history/context.rs  # new: neighbouring messages of a chat, blocks
|-- history/chats.rs    # members, match, CHAT resolved with folding
|-- history/contacts.rs # new: Contact, --from, --grep of contacts
|-- history/record.rs   # fields forwarded, hit, block, match
|-- cmd/search.rs       # options, summary, context, the note of the limit
|-- cmd/chats.rs, cmd/contacts.rs, cmd/messages.rs, cmd/attachments.rs
`-- cli/source.rs       # the global --phones
tests/
|-- support/history.rs  # forwarded messages, flags, contacts for phones and forms
`-- golden.rs, golden/  # new cases of search, chats, contacts, messages --deleted
```

**Structure Decision**: one crate, the layers of 015. Matching of text and phones is in `history`
(pure functions with unit tests), type names and bits of Viber in `viber`, options and output in
`cmd`.

## Steps (PRs)

1. The plan and the tasks (this PR), the spec in English.
2. US2: `chats --grep`, `contacts --grep` - folding, phones, the Viber name, members, `match`.
3. US1 and FR-023: `search` without a text, `--from`, `--type`, `--kind`, `--deleted` (also
   `messages`, `attachments`), the fields `hit`, `block`, `match`.
4. US3 and US6: `--word`, `--regex`, `--forms`, `--fuzzy` (dependencies `regex`, `rust-stemmers`).
5. US4 and US5: context, `--summary --by chat`, `--oldest`, the number of matches on stderr.
6. FR-020: `forwarded` in every message record.
7. FR-019: `--phones`.

## Complexity Tracking

No violations of the constitution.
