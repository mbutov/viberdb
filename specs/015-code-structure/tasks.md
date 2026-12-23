# Tasks: Code structure

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: the R0 golden outputs protect all steps; at each step `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test -- --skip info_chats_messages`.

## Steps (each is a separate PR)

- [x] R0 Golden outputs: `tests/support/history.rs` - a generator of synthetic histories of schemas 69, 83, 85;
  `tests/golden.rs` - info, chats `--all`, contacts, messages (`--reactions`, `--last`), search
  (`--meta`), events `--after`, sql in three formats on `--plain` of each schema; synthetic
  profile: info, messages `--files`, attachments, backup and reading `--backup`; `VIBERDB_BLESS=1`
- [x] R1 `[lints]` in `Cargo.toml` and `clippy.toml` (limits 60 lines, 5 arguments, complexity 15),
  small fixes, `#[expect(..., reason)]` in places that go away in R4-R6
- [x] R2 Breaking the cycles `wal <-> live` (`io.rs`) and `paths <-> platform` (`home()` in platform);
  `base/json.rs` (`plain`, `truthy`, `is_true`, `hex`, `clean`), `base/hash.rs` (md5, sha256)
- [x] R3 Moving files into the directories `base/ store/ setup/ out/ history/` without changing the logic;
  `#[path]` in tests, paths in `release.yml`, the Code section in `AGENTS.md`
- [x] R4 `out::Sink`/`Record`; `main.rs` -> `cli/` + `cmd/<command>.rs` with `Params` (clap) and
  `run(ctx, &params, sink)`; notes through `Sink`; `Command::accepts`
- [x] R5 `viber/`: `Layout::detect`, SQL fragments, codes, SQL `info`, SQL `deletions`, `migrate.rs`
- [x] R6 `data.rs` -> `history/{mod,chats,message,filter,search,follow,files,time}.rs`; `files`
  gets directories instead of `Profile`
- [x] R7 Typed records: `Message`, `Chat`, `Contact`, `Event`, an attachment line with `json()`
  and `text()`
- [x] R8 `store/source.rs`: `SourceSpec`, `Ready`, `Origin` (Live, Plain, Backup); `cmd::Ctx::open`
- [x] R9 `tests/architecture.rs` (layers and Viber table names); rules in `AGENTS.md`; a separate PR
  with the wording for the constitution (do not merge: the owner approves it)

## Deviations from the review

- Backup 002 is a separate layer `src/backup/` above `store` and `history`: it reads the history (messages and
  their files) and writes its own, and `store` and `history` do not know about each other.
- `SourceSpec`, `Ready`, `Origin` are in `cmd/ctx.rs`, not in `store/source.rs`: the `--backup` source reads
  the backup manifest (the `backup` layer), and `store` does not see it. The locking rule is the same: `Ctx::ready` gives
  the path, `Ctx::open` opens it.
- `Sink` without `Flow::Stop`: only MCP pages (011) need it, 011 will add it; `Accepts` without the
  `mcp` field for the same reason.
- The `cli` and `cmd` layers use `setup` (update of the old binary at start, install).
- Viber table names outside `src/viber/`: the merge of the backup history (`backup/history.rs`) and the backup README
  (`backup/manifest.rs`) were exceptions with a reason in `tests/architecture.rs`. Decided (#100): the merge SQL
  and the tables that it carries over are in `viber/merge.rs`, the README lines with table names are in
  `viber/readme.rs` (the README.txt text is the same byte for byte); the test has no exceptions.
- Long functions of backup 002 (`merge`, `run`, `check`, `load_side`, the arguments of `plan`/`carry`) had
  `#[expect(..., reason)]`. Decided (#99): they are split into steps, the arguments of `plan` and `carry` are collected into
  the structs `Scope` and `Carry`; the code has no `#[expect]` for the `clippy.toml` limits.
- Files longer than 500 lines of code: `store/cache.rs`, `backup/history.rs`. Decided (#101): these are the directories
  `store/cache/` (`mod`, `meta`, `report`, `update`, `rebuild`, `pages`, `copy`, tests in `tests.rs` and
  `deletion_tests.rs`) and `backup/history/` (`mod`, `sides`, `merge`, `carry`, `tests.rs`), each file
  shorter than 500 lines of code.
- JSON of the `edited` event of a call record: `edit_of` is now before `edited`, as in the other edits
  (R7, the only output change).

