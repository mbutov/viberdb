# Tasks: Структура кода

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

**Tests**: эталоны R0 - страховка всех шагов; на каждом шаге `cargo fmt --check`,
`cargo clippy --all-targets -- -D warnings`, `cargo test -- --skip info_chats_messages`.

## Шаги (каждый - отдельный PR)

- [x] R0 Эталоны: `tests/support/history.rs` - генератор синтетических историй схем 69, 83, 85;
  `tests/golden.rs` - info, chats `--all`, contacts, messages (`--reactions`, `--last`), search
  (`--meta`), events `--after`, sql в трёх форматах на `--plain` каждой схемы; синтетический
  профиль: info, messages `--files`, attachments, backup и чтение `--backup`; `VIBERDB_BLESS=1`
- [x] R1 `[lints]` в `Cargo.toml` и `clippy.toml` (пороги 60 строк, 5 аргументов, сложность 15),
  мелкие правки, `#[expect(..., reason)]` на местах, которые уйдут в R4-R6
- [x] R2 Разрыв циклов `wal <-> live` (`io.rs`) и `paths <-> platform` (`home()` в platform);
  `base/json.rs` (`plain`, `truthy`, `is_true`, `hex`, `clean`), `base/hash.rs` (md5, sha256)
- [x] R3 Переезд файлов по каталогам `base/ store/ setup/ out/ history/` без правки логики;
  `#[path]` в тестах, пути в `release.yml`, раздел Code в `AGENTS.md`
- [x] R4 `out::Sink`/`Record`; `main.rs` -> `cli/` + `cmd/<команда>.rs` с `Params` (clap) и
  `run(ctx, &params, sink)`; заметки через `Sink`; `Command::accepts`
- [x] R5 `viber/`: `Layout::detect`, SQL-фрагменты, коды, SQL `info`, SQL `deletions`, `migrate.rs`
- [x] R6 `data.rs` -> `history/{mod,chats,message,filter,search,follow,files,time}.rs`; `files`
  получает каталоги вместо `Profile`
- [x] R7 Типизированные записи: `Message`, `Chat`, `Contact`, `Event`, строка вложения с `json()`
  и `text()`
- [x] R8 `store/source.rs`: `SourceSpec`, `Ready`, `Origin` (Live, Plain, Backup); `cmd::Ctx::open`
- [x] R9 `tests/architecture.rs` (слои и имена таблиц Viber); правила в `AGENTS.md`; отдельный PR
  с фразами для конституции (не сливать: утверждает владелец)

## Отклонения от разбора

- Копия 002 - отдельный слой `src/backup/` над `store` и `history`: она читает историю (сообщения и
  их файлы) и пишет свою, а `store` и `history` друг о друге не знают.
- `SourceSpec`, `Ready`, `Origin` - в `cmd/ctx.rs`, не в `store/source.rs`: источник `--backup` читает
  опись копии (слой `backup`), а `store` его не видит. Правило блокировок то же: `Ctx::ready` даёт
  путь, `Ctx::open` открывает.
- `Sink` без `Flow::Stop`: он нужен только страницам MCP (011), его добавит 011; `Accepts` без поля
  `mcp` по той же причине.
- Слои `cli` и `cmd` используют `setup` (обновление старого бинарника при запуске, install).
- Имена таблиц Viber вне `src/viber/`: слияние истории копии (`backup/history.rs`) и README копии
  (`backup/manifest.rs`) были исключениями с причиной в `tests/architecture.rs`. Решено (#100): SQL
  слияния и таблицы, которые оно переносит, - в `viber/merge.rs`, строки README с именами таблиц - в
  `viber/readme.rs` (текст README.txt тот же байт в байт); исключений в тесте нет.
- Длинные функции копии 002 (`merge`, `run`, `check`, `load_side`, аргументы `plan`/`carry`) были с
  `#[expect(..., reason)]`. Решено (#99): они разделены на шаги, аргументы `plan` и `carry` собраны в
  структуры `Scope` и `Carry`; `#[expect]` по порогам `clippy.toml` в коде нет.
- Файлы больше 500 строк кода: `store/cache.rs`, `backup/history.rs`. Решено (#101): это каталоги
  `store/cache/` (`mod`, `meta`, `report`, `update`, `rebuild`, `pages`, `copy`, тесты в `tests.rs` и
  `deletion_tests.rs`) и `backup/history/` (`mod`, `sides`, `merge`, `carry`, `tests.rs`), каждый файл
  меньше 500 строк кода.
- JSON события `edited` записи звонка: `edit_of` теперь перед `edited`, как у остальных правок
  (R7, единственное изменение вывода).

