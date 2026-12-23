# Contract: командная строка

## `viberdb backup DIR [--no-files] [--force]`

- Источник - профиль (`--profile`, `--account`, `--machine-id`, `--user`, `--key`, `--downloads`,
  `--refresh` как у остальных команд); без `--account` - все аккаунты профиля с `viber.db`.
- `DIR` должен существовать (иначе код 1, ничего не создаётся); внутри профиля Viber - код 1 и с
  `--force`; непустой и без `viberdb-backup.json` - код 1 без `--force`.
- `--no-files` - только история (без файлов, миниатюр и аватаров).
- `--force` - принять непустой чужой каталог; чужие файлы не трогаются.
- С `--backup` или `--plain` - код 1 (источник копии - только профиль).
- Второй запуск на тот же `DIR` во время первого - код 1, `DIR` не меняется.
- Нет места - код 1 до записи. Ключ не подошёл, аккаунтов нет - код 1, копия не меняется.
- Схема профиля новее известных - история профиля сохраняется в `unsupported/`, код 1, подсказка
  `viberdb upgrade`.
- stdout - сводка по аккаунту в `--format`:

| Поле | Тип | Смысл |
| --- | --- | --- |
| `account` | строка | телефон |
| `path` | строка | файл истории |
| `state` | строка | местное время состояния профиля |
| `messages` | число | сообщений в истории копии |
| `new_messages` | число | сообщений профиля, которых не было в копии |
| `files` | число | файлов, скопированных этим запуском (с миниатюрами и аватарами) |
| `missing_files` | число | файлов сообщений, которых нет ни в копии, ни на машине |
| `deleted` | число | сообщений с пометкой "удалено в Viber" |
| `bytes` | число | записано в `DIR` этим запуском |

- stderr при успехе пуст; предупреждения - ответ по прежнему кэшу (001), не удалось сделать `DIR` личным.

## `viberdb backup --check [--repair] DIR`

- Код 0 - копия цела (после `--repair` - если проблем не осталось), иначе 1.
- stderr - по строке на проблему: `<путь относительно DIR>: <что>` (`missing`, `size`, `md5`,
  `damaged`, `extra`, `removed`, `restored`); без текста сообщений.
- stdout - запись на аккаунт: `account`, `files`, `problems`, `removed`, `restored`.
- `--repair` без `--check` - ошибка разбора аргументов, код 1.

## Глобальный `--backup DIR`

- Открывает историю аккаунта копии: `--account PHONE`, иначе аккаунт по умолчанию описи.
- Работают: `info`, `chats`, `contacts`, `messages` (с `--files` - пути внутри копии), `search`,
  `attachments` (файлы из копии, `--copy-to` копирует из неё), `sql`.
- Код 1 с объяснением: `decrypt`, `watch`, `events`, `backup`; `--backup` вместе с `--plain`.
- Записи сообщений помеченных: `deleted_in_viber` (местное время), `deleted_for` (`everyone`, `me`);
  у остальных этих полей нет.

## `info --backup DIR`

Поля: `backup` (путь), `created`, `updated`, `viberdb`, `machine`, `platform`, `accounts` (список:
`id`, `nick`, `default`, `in_profile`, `state`, `viber_version`, `schema_version`, `key_scheme`,
`messages`, `deleted`, `files`, `schema_changes`), а для выбранного аккаунта - `account`, `decrypted`
(путь истории), `schema_version`, `schema_described`, `viber_version`, `events`, `chats`, `contacts`,
`last_event`.

## `uninstall`

Не трогает каталоги копий (FR-021): удаляет только кэш и установленную команду.
