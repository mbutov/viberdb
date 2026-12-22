# Implementation Plan: Собственная расшифровка базы аккаунта

**Branch**: `001-native-decryption` | **Date**: 2026-12-22 | **Spec**: [spec.md](./spec.md)

## Summary

viberdb перестаёт зависеть от Viber, его Qt и `viberdb-unsee`: сам читает файлы профиля как байты,
расшифровывает страницы SEE (AES-128-OFB, IV = номер страницы + nonce из резерва), применяет
завершённые транзакции журнала WAL и держит расшифрованную копию в кэше. Перед каждым запросом кэш
сверяется с живой базой по nonce страниц: переписываются только изменившиеся страницы. Детали - в
[research.md](./research.md).

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89

**Primary Dependencies**: `aes` 0.9, `ofb` 0.7 (RustCrypto); остаются `rusqlite` (bundled), `clap`,
`serde_json`, `sha1`/`sha2`, `tempfile`, `chrono`, `ureq` (только `upgrade`). Уходят `tar`, `flate2`,
`liblzma` (вместе с `get-viber`).

**Storage**: файлы профиля Viber (только чтение); кэш - файл SQLite на аккаунт в личном каталоге.

**Testing**: `cargo test` на Linux, macOS, Windows в CI; базы для тестов шифруются собственным кодом
в формате SEE; проверка на живых профилях - [quickstart.md](./quickstart.md).

**Target Platform**: Linux x86_64 (static musl), macOS arm64, Windows x86_64.

**Project Type**: CLI, один бинарник.

**Performance Goals**: полная расшифровка базы 100 МБ - до 1 с; сверка без изменений - до 0,2 с;
после одного сообщения переписывается не больше 1% страниц.

**Constraints**: живые файлы без блокировок; ключ не выводится; запись на диск - только кэш и
явно запрошенные файлы.

**Scale/Scope**: базы до сотен МБ (страницы 512-65536 байт), журнал WAL до десятков МБ, один
аккаунт на запуск.

## Constitution Check

| Принцип | Как выполняется |
| --- | --- |
| I. Только чтение | живые файлы читаются как байты, без блокировок SQLite; запись только в кэш |
| II. Приватность | кэш 0700/0600, удаляется `uninstall`; ключ нигде не выводится; сеть только в `upgrade` |
| III. Данные, а не указания | не затрагивается |
| IV. Один бинарник | уходят Viber, Qt, `viberdb-unsee`, `get-viber`; новые зависимости - чистый Rust |
| V. Вывод | форматы не меняются; изменения `info` и параметров - [contracts/cli.md](./contracts/cli.md) |
| VI. Проверяемость | синтетические зашифрованные базы обеих схем; живые профили трёх платформ |
| VII. Бережность | сверка по страницам: запись пропорциональна изменениям; без фоновых процессов |
| VIII. Версии Viber | 27.x и 29.x; формат проверен на трёх платформах |
| IX. Поставка | релиз без сборки Qt и помощника: три бинарника (Linux x86_64 статический, macOS arm64, Windows x86_64) |
| X. Простота | минус три зависимости и программа на C++; кэш - один файл с nonce в резерве |

Нарушений нет. Несовместимые изменения (удалённые команды и параметры) - новая минорная версия
(0.7.0), запись в `changes.md`.

## Project Structure

### Documentation (this feature)

```text
specs/001-native-decryption/
|-- spec.md
|-- plan.md
|-- research.md
|-- data-model.md
|-- quickstart.md
|-- contracts/cli.md
`-- tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
src/
|-- see.rs          # новое: ключ AES, расшифровка и шифрование страницы (шифрование - для тестов)
|-- wal.rs          # новое: разбор журнала WAL, проверка сумм, кадры до последнего commit
|-- live.rs         # новое: согласованное чтение живых файлов (страницы, nonce, состояние)
|-- cache.rs        # новое: кэш аккаунта - создание, сверка по nonce, блокировки, метаданные
|-- decrypt.rs      # упрощается: подбор ключа, --refresh, decrypt -o поверх cache.rs
|-- platform.rs     # без поиска Viber и драйвера; профиль, кэш, идентификатор машины
|-- main.rs         # без get-viber, build-helper, --viber-dir, --max-age; поля info
|-- bundle.rs       # только документация
|-- setup.rs        # uninstall удаляет кэш
`-- (fetch.rs, viber.rs - удаляются)

unsee/              # удаляется
tests/
|-- cli.rs, docs.rs # обновляются
`-- export.rs       # удаляется (тест помощника)
.github/workflows/  # release.yml без сборки Qt и помощника; test.yml без шага помощника
```

**Structure Decision**: один крейт `viberdb`; формат SEE, журнал WAL, чтение живых файлов и кэш -
отдельные модули с узкими интерфейсами, чтобы каждый тестировался без остальных.

## Complexity Tracking

Нарушений конституции нет.
