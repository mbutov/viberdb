# Contract: командная строка

Изменения интерфейса viberdb в этой функции. Остальное поведение команд не меняется.

## Удаляется

| Что | Было |
| --- | --- |
| `viberdb get-viber` | скачивание библиотек Viber (Linux) |
| `viberdb build-helper` | сборка `viberdb-unsee` |
| `--viber-dir DIR`, `VIBER_DIR` | каталог установки Viber |
| `--max-age SECONDS`, `VIBERDB_MAX_AGE` | возраст копии в кэше |

Запуск с удалённым или неверным параметром завершается ошибкой разбора аргументов с кодом 1
(конституция, V: при ошибке код выхода 1), а не кодом 2, который по умолчанию даёт разбор
аргументов.

## Остаётся

- `--refresh`: пересоздать кэш аккаунта с нуля.
- `--key HEX`, `--machine-id ID|FILE`, `--user NAME`, `--profile DIR`, `--account PHONE`,
  `--plain FILE` - как раньше.
- `decrypt -o FILE [--force]` - проверки цели как раньше; содержимое - сверенный кэш.
- `sql QUERY` - один читающий запрос к кэшу (FR-016, FR-017): разрешены чтение, `SELECT`,
  рекурсивные CTE, функции кроме `load_extension`, читающие прагмы (`table_info(T)` и подобные с
  именем таблицы, `user_version` и подобные без значения). Запись, `ATTACH`, `VACUUM` (в том числе
  `VACUUM INTO`), временные таблицы, прагмы с присваиванием - код 1 и
  `sql only reads: this statement would write or change the connection`. Уже сделано в PR #82.

## `info`

- Убираются поля: `viber_dir`, `viber_found`, `viber_downloaded`, `unsee`.
- Добавляются поля: `cache` (путь копии), `synced` (время последней сверки),
  `sync` (`fresh` - сверено сейчас, `current` - изменений не было, `stale` - ответ по прежнему кэшу).

## Сообщения и коды выхода

| Случай | Код | stderr |
| --- | --- | --- |
| ключ не подошёл | 1 | `no key opened <db> (tried: ...)` + подсказка про идентификатор машины |
| формат не распознан | 1 | `viber.db: unsupported encryption (reserve N, ...)` |
| файл повреждён | 1 | `viber.db: page N: ...` |
| 5 неудачных чтений, кэш есть | 0 | `viberdb: Viber kept writing; the data may lag behind (cache of <time>)` |
| 5 неудачных чтений, кэша нет | 1 | `... kept changing while it was read; try again` |

Ключ не появляется ни в одном сообщении.
