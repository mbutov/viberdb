# Tasks: Структура кода

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: эталоны R0 - страховка всех шагов; на каждом шаге `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test -- --skip info_chats_messages`.

## Шаги (каждый - отдельный PR)

- [ ] R0 Эталоны: `tests/support/history.rs` - генератор синтетических историй схем 69, 83, 85;
  `tests/golden.rs` - info, chats `--all`, contacts, messages (`--reactions`, `--last`), search
  (`--meta`), events `--after`, sql в трёх форматах на `--plain` каждой схемы; синтетический
  профиль: info, messages `--files`, attachments, backup и чтение `--backup`; `VIBERDB_BLESS=1`
- [ ] R1 `[lints]` в `Cargo.toml` и `clippy.toml` (пороги 60 строк, 5 аргументов, сложность 15),
  мелкие правки, `#[expect(..., reason)]` на местах, которые уйдут в R4-R6
- [ ] R2 Разрыв циклов `wal <-> live` (`io.rs`) и `paths <-> platform` (`home()` в platform);
  `base/json.rs` (`plain`, `truthy`, `is_true`, `hex`, `clean`), `base/hash.rs` (md5, sha256)
- [ ] R3 Переезд файлов по каталогам `base/ store/ setup/ out/ history/` без правки логики;
  `#[path]` в тестах, пути в `release.yml`, раздел Code в `AGENTS.md`
- [ ] R4 `out::Sink`/`Record`; `main.rs` -> `cli/` + `cmd/<команда>.rs` с `Params` (clap) и
  `run(ctx, &params, sink)`; заметки через `Sink`; `Command::accepts`
- [ ] R5 `viber/`: `Layout::detect`, SQL-фрагменты, коды, SQL `info`, SQL `deletions`, `migrate.rs`
- [ ] R6 `data.rs` -> `history/{mod,chats,message,filter,search,follow,files,time}.rs`; `files`
  получает каталоги вместо `Profile`
- [ ] R7 Типизированные записи: `Message`, `Chat`, `Contact`, `Event`, строка вложения с `json()`
  и `text()`
- [ ] R8 `store/source.rs`: `SourceSpec`, `Ready`, `Origin` (Live, Plain, Backup); `cmd::Ctx::open`
- [ ] R9 `tests/architecture.rs` (слои и имена таблиц Viber); правила в `AGENTS.md`; отдельный PR
  с фразами для конституции (не сливать: утверждает владелец)
