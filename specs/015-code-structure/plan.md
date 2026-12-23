# Implementation Plan: Структура кода

**Branch**: `015-code-structure` | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

## Summary

Код раскладывается по каталогам-слоям одного крейта без изменения поведения. Сначала эталонные
выводы (R0), затем линты (R1), разрыв циклов и общие помощники (R2), переезд файлов (R3), команды
как `Params` + `run(ctx, &params, sink)` (R4), знание о схемах в `viber/` (R5), разрезание `data.rs`
(R6), типизированные записи (R7), источники данных (R8), тест слоёв и правила в `AGENTS.md` (R9).
Основа - разбор архитектуры от 2026-12-23 (разделы 3-5).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: без новых.

**Testing**: `cargo test`; эталоны `tests/golden.rs` (Unix), синтетические базы схем 69/83/85
(`tests/support/history.rs`) и зашифрованный профиль (`tests/support/sample.rs`).

**Constraints**: эталоны побайтно; правило блокировок кэша (013); `tests/smoke.rs` в этой работе
запускается только с `--skip info_chats_messages`.

## Constitution Check

| Принцип | Как выполняется |
| --- | --- |
| I-IV | поведение не меняется |
| V. Вывод | эталоны трёх форматов; поля записи задаются в одном `json()` |
| VI. Проверяемость | эталоны на каждой схеме; тест слоёв в CI |
| X. Простота | один крейт; два трейта (`Record`, `Sink`); схемы - перечисление, не трейт |

## Слои

```
main.rs -> cli -> cmd -> history, store -> viber -> base
                   cmd -> out, setup -> base
```

| Слой | Назначение | Может зависеть от |
| --- | --- | --- |
| base | ошибка, пути, платформа, прерывание, JSON-помощники, хеши | - |
| viber | схемы 69/83/85, таблицы и столбцы, коды, SQL-фрагменты, перевод 69 -> 83 | base |
| store | профиль, ключи, SEE, WAL, живая база, кэш, журнал и удаления, копия 002, источник | viber, base |
| history | записи, разбор CHAT, запросы, слежение, поиск файлов по каталогам, время | viber, base |
| out | `Sink`, `Record`, text/tsv/json | base |
| setup | install, upgrade, uninstall, сеть, документация в бинарнике | base |
| cmd | команды: `Params`, `run` | history, store, out, setup, viber, base |
| cli | argv, глобальные параметры, коды выхода, stdout/stderr | cmd, store, out, base |

## Раскладка файлов 002 и 013

- `src/backup/{mod,check,files,manifest,history}.rs` -> `src/store/backup/`; `migrate.rs` (перевод
  69 -> 83, знание о таблицах) -> `src/viber/migrate.rs`.
- `src/journal.rs` (журнал удалений рядом с кэшем) -> `src/store/journal.rs`.
- `src/deletions.rs` (сравнение строк до и после сверки, часть сверки кэша) -> `src/store/deletions.rs`,
  SQL таблиц - через `viber`.
- `src/watch.rs`: курсор и события после курсора -> `src/history/follow.rs`; цикл ожидания -
  `src/cmd/{watch,events}.rs`.

## Шаги

См. [tasks.md](./tasks.md). Каждый шаг - ветка `refactor-r<N>-...`, PR "Code structure R<N>: ...",
зелёный CI, эталоны без изменений или с объяснением.

## Риски

- Тексты text/tsv: страхует R0.
- JSON типизированной записи (null против "", число против строки): поля "как хранит Viber"
  остаются `Value`, эталоны json побайтно.
- Правило блокировок: тесты кэша и `tests/cli.rs` остаются.
- Пути, на которые ссылаются снаружи: `release.yml` (`src/platform.rs`), `#[path]` в тестах,
  имена файлов в `AGENTS.md`.
