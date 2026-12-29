---
description: "Как открыть зашифрованную viber.db, выгрузить чаты Viber Desktop, сохранить и перенести историю Viber на новый компьютер, искать по всем сообщениям и дать её прочитать AI-агенту - с viberdb."
---

# Вопросы и ответы

Короткие ответы на то, что спрашивают об истории Viber Desktop; в каждом - ссылка на подробности на
[главной странице](index.md).

## Как установить viberdb?

Скачать бинарник для своей платформы из [релизов](https://github.com/mbutov/viberdb/releases): он
работает без установки, а `viberdb install` делает его командой. Или поручить это агенту с терминалом
(Claude Code, Codex, Gemini CLI), написав ему:

```text
Установи viberdb по инструкции https://mbutov.github.io/viberdb/ru/llms.txt и подключи его скилл.
```

См. [установку](install.md).

## Как открыть зашифрованную viber.db ("file is not a database")?

Новые версии Viber шифруют базу истории `viber.db` (SQLite Encryption Extension), поэтому DB Browser for
SQLite, DBeaver и `sqlite3` пишут "file is not a database" или просят пароль. viberdb находит ключ на
машине, которой принадлежит профиль, и читает базу без запущенного Viber:

```bash
viberdb chats                         # чаты профиля этого пользователя
viberdb decrypt -o viber-plain.db     # обычная копия SQLite для других программ
```

Копии с другой машины нужен её идентификатор (`--machine-id`): см.
[как расшифровать viber.db](decrypt-viber-db.md).

## Как выгрузить чаты Viber Desktop?

`viberdb export "Алиса" -o ./alice` пишет чат HTML-страницами, которые открываются в любом браузере, с
полученными файлами и сообщениями в JSON Lines. См.
[как выгрузить чаты Viber](export-viber-chats.md).

## Как сделать резервную копию истории Viber Desktop?

На компьютере у Viber резервной копии нет: история живёт только в профиле. `viberdb backup КАТАЛОГ`
делает копию истории и полученных файлов, а `viberdb install --service backup КАТАЛОГ` поддерживает её
в фоне. Копия хранит то, что Viber удалил, например сообщения, которые собеседник удалил у всех, с
отметкой. См. [резервную копию](backup.md).

## Как перенести историю Viber на новый компьютер?

`viberdb decrypt -o viber-plain.db` на старом компьютере, затем положить файл вместо `viber.db` того же
аккаунта на новом: Viber зашифрует его ключом новой машины. Работает между Linux, macOS и Windows. См.
[перенос истории в другой Viber](profiles.md#перенос-истории-в-другой-viber).

## Как искать по всем сообщениям Viber на компьютере?

`viberdb search "счёт"` ищет во всех чатах; `--forms` находит другие формы слов (русские и английские),
`--fuzzy` - слова с опечатками, `--regex` - шаблон; `--chat`, `--from` и `--since` сужают поиск. См.
[поиск](usage.md#поиск).

## Можно ли увидеть сообщение, которое удалил собеседник?

Только если оно попало в резервную копию до удаления: Viber стирает текст из своей базы. Резервная
копия хранит такие сообщения с текстом и отметкой, а `viberdb --backup КАТАЛОГ search --deleted`
показывает их.

## Где Viber Desktop хранит историю?

В профиле пользователя: `~/.ViberPC` в Linux, `~/Library/Application Support/ViberPC` в macOS,
`%APPDATA%\ViberPC` в Windows; сообщения - в `<телефон>/viber.db`, полученные файлы - в
`ViberDownloads`.

## Как дать AI-агенту прочитать мою историю Viber?

Агенту с терминалом (Claude Code, Codex, Gemini CLI) достаточно скилла: `viberdb install --skill` или
`npx skills add mbutov/viberdb`, и агент сам вызывает команды viberdb. Приложениям без терминала (Claude
Desktop, Cursor, VS Code) нужен сервер MCP: `viberdb install --mcp claude-desktop` или `viberdb.mcpb` из
выпуска. Ставить и то и другое не нужно. См. [работу с агентом](agents.md) и
[MCP-сервер для Viber](viber-mcp-server.md).

## Какие версии Viber читаются?

Viber Desktop от 13.3 до 29.x в Linux, macOS (Apple Silicon) и Windows: все схемы базы, которые они
оставляют. См. [версии Viber](versions.md).

## Это безопасно? Отправляет ли viberdb мою историю куда-нибудь?

viberdb только читает: ничего не пишет в профиль Viber и не может отправить, изменить или удалить
сообщения. В сеть ходит только проверить, нет ли новой версии себя. Расшифрованные копии остаются на
машине, доступные только пользователю. См. [приватность](index.md#приватность).
