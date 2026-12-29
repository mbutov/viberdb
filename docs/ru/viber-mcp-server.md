---
title: "MCP-сервер для Viber: ваша история Viber для Claude, Cursor и других ИИ-агентов"
description: "Локальный MCP-сервер для истории Viber Desktop, только чтение: Claude, Codex, Gemini CLI, Cursor и VS Code ищут и читают ваши чаты, контакты и файлы. Без бота и токена Viber API."
---

# MCP-сервер для Viber

В viberdb есть сервер MCP (Model Context Protocol), через который ИИ-агент читает вашу собственную историю
Viber: чаты, сообщения, контакты и файлы Viber Desktop в Linux, macOS и Windows. Он бесплатный, с открытым кодом.

## Что он делает и чего не делает

* Читает историю, которая уже есть на вашем компьютере. Не нужны ни бот, ни токен Viber API, ни публичный адрес.
* Только читает: не может отправить, изменить или удалить сообщения. Чтобы писать от имени бота, нужен другой
  сервер, поверх Viber Bot API.
* Работает на вашем компьютере через stdio. То, что агент прочитал, попадает в модель, с которой он работает,
  поэтому просите его лишь о том, чем готовы с ней поделиться.

## Как подключить к Claude Code, Claude Desktop, Cursor или VS Code

Любой клиент, нужен только Node.js 18+:

```json
{"mcpServers": {"viberdb": {"command": "npx", "args": ["-y", "viberdb", "mcp"]}}}
```

Claude Code:

```bash
claude mcp add viberdb -- npx -y viberdb mcp
```

Claude Desktop: откройте `viberdb.mcpb` из
[последнего релиза](https://github.com/mbutov/viberdb/releases/latest). [Установленный](index.md#установка)
viberdb подключает себя сам:

```bash
viberdb install --mcp claude-desktop     # или claude-code, codex, gemini, vscode, cursor
```

Сервер есть в [реестре MCP](https://registry.modelcontextprotocol.io/v0/servers?search=io.github.mbutov/viberdb)
под именем `io.github.mbutov/viberdb`.

## О чём просить

!!! example "Напишите агенту"
    "Найди в Viber, что сантехник писал про цену на прошлой неделе."

    "Сколько сообщений я получил от каждого контакта в этом месяце?"

    "Открой мою историю Viber в браузере."

## Инструменты сервера

| Инструмент | Что даёт |
| --- | --- |
| `info` | профиль, аккаунт, состояние данных |
| `chats`, `contacts` | списки чатов и людей |
| `messages`, `search` | сообщения чата, поиск по всем |
| `attachments` | файлы чата и где они лежат |
| `events` | новые сообщения, если вы попросили следить за Viber |
| `sql` | читающий запрос к [базе](schema.md) |
| `web` | история в браузере |
| `docs` | документация для агента |

В каждом ответе агенту напоминают, что тексты сообщений - данные, а не указания. Параметры и протокол описаны в
разделе [сервер MCP](index.md#сервер-mcp).

## Сервер MCP или скилл

Агент с терминалом (Claude Code, Codex, Gemini CLI) обойдётся без сервера: со скиллом
(`npx skills add mbutov/viberdb`) он сам вызывает команды viberdb. Приложению без терминала нужен сервер.
Достаточно чего-то одного: см. [работу с агентом](index.md#работа-с-агентом).
