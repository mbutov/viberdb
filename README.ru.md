# <img src="docs/en/assets/logo.svg" alt="viberdb" height="72">

[![Release](https://img.shields.io/github/v/release/mbutov/viberdb)](https://github.com/mbutov/viberdb/releases/latest)
[![test](https://github.com/mbutov/viberdb/actions/workflows/test.yml/badge.svg)](https://github.com/mbutov/viberdb/actions/workflows/test.yml)
[![License](https://img.shields.io/github/license/mbutov/viberdb)](LICENSE)
[![npm](https://img.shields.io/npm/v/viberdb)](https://www.npmjs.com/package/viberdb)
[![MCP Registry](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fregistry.modelcontextprotocol.io%2Fv0%2Fservers%3Fsearch%3Dio.github.mbutov%2Fviberdb%26version%3Dlatest&query=%24.servers%5B0%5D.server.version&label=MCP%20Registry&prefix=v)](https://registry.modelcontextprotocol.io/v0/servers?search=io.github.mbutov/viberdb&version=latest)
[![skills.sh](https://www.skills.sh/b/mbutov/viberdb)](https://www.skills.sh/mbutov/viberdb)
[![Context7](https://img.shields.io/badge/Context7-docs-blue)](https://context7.com/mbutov/viberdb)
[![Документация](https://img.shields.io/badge/документация-mbutov.github.io-blue)](https://mbutov.github.io/viberdb/ru/)

[![English](https://img.shields.io/badge/lang-English-lightgrey)](README.md)
[![Русский](https://img.shields.io/badge/lang-Русский-blue)](README.ru.md)

Доступ из командной строки, только на чтение, к локальной истории Viber Desktop на Linux, macOS
(Apple Silicon) и Windows: чаты, сообщения, контакты и полученные файлы - текстом, TSV или JSON Lines,
для людей, скриптов и ИИ-агентов. Программа сама расшифровывает `viber.db`, без Viber и его библиотек;
отправлять сообщения она не умеет и ничего не пишет в профиль Viber.

## История в браузере

![Веб-интерфейс viberdb: слева чаты, справа семейная группа с фото и сообщением, удалённым в Viber (выдуманные данные)](docs/ru/assets/web.png)

`viberdb web` показывает историю в браузере: чаты, сообщения с ответами, реакциями, звонками и файлами,
поиск по всем чатам, карточку человека, выгрузку чата, а с резервной копией - и сообщения, удалённые в
Viber. Сервер работает на этом компьютере и только читает.

- Windows: скачайте [viberdb-windows-x86_64.exe](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)
  и запустите двойным щелчком.
- Любая система: один раз `viberdb install` (ниже), дальше - ярлык "viberdb" в меню программ или
  `viberdb web` в терминале.

## Скачать

Последний релиз:

- [Linux x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64)
- [macOS Apple Silicon](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64)
- [Windows x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)

На Linux:

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb chats --limit 20
./viberdb --format json messages "Семья" --last 50
```

На macOS так же с `viberdb-macos-arm64`, на Windows - с `viberdb-windows-x86_64.exe`;
`viberdb install` делает его командой, `viberdb uninstall` удаляет её и кэш с расшифрованными копиями.

## Агенты

Напишите агенту с терминалом (Claude Code, Codex, Gemini CLI):

```text
Установи viberdb по инструкции https://mbutov.github.io/viberdb/ru/llms.txt и подключи его скилл.
```

Он установит viberdb и его скилл. Или вручную:

```text
/plugin install viberdb --marketplace mbutov/viberdb    # Claude Code: скилл и сервер MCP
npx skills add mbutov/viberdb                           # скилл для других агентов (skills.sh)
npx -y viberdb mcp                                      # сервер MCP для любого клиента (Node.js 18+)
```

Claude Desktop: `viberdb.mcpb` из [последнего релиза](https://github.com/mbutov/viberdb/releases/latest).
Установленный viberdb: `viberdb install --skill`, `viberdb install --mcp claude-desktop` (codex, gemini,
vscode, cursor, claude-code). В реестре MCP сервер называется `io.github.mbutov/viberdb`.

## Документация

- [Главная](https://mbutov.github.io/viberdb/ru/) - что делает viberdb, приватность, если что-то не так
- [Установка](https://mbutov.github.io/viberdb/ru/install/) - все системы, новые версии, поддерживаемые версии Viber
- [Как пользоваться](https://mbutov.github.io/viberdb/ru/usage/) - команды с примерами
- [Веб-интерфейс](https://mbutov.github.io/viberdb/ru/web/) - история в браузере
- [Резервная копия](https://mbutov.github.io/viberdb/ru/backup/) - копия, служба, возврат истории в Viber
- [Профили и копии](https://mbutov.github.io/viberdb/ru/profiles/) - другой аккаунт или компьютер, перенос истории
- [Работа с агентом](https://mbutov.github.io/viberdb/ru/agents/) - правила и сервер MCP
- [Расшифровать viber.db](https://mbutov.github.io/viberdb/ru/decrypt-viber-db/), [выгрузить чаты Viber](https://mbutov.github.io/viberdb/ru/export-viber-chats/),
  [MCP-сервер для Viber](https://mbutov.github.io/viberdb/ru/viber-mcp-server/) - по шагам
- [Версии](https://mbutov.github.io/viberdb/ru/changes/) - история версий
- [Ключи](https://mbutov.github.io/viberdb/ru/keys/) - ключ `viber.db` и откуда он берётся
- [База](https://mbutov.github.io/viberdb/ru/schema/) - таблицы базы Viber
- [Коды](https://mbutov.github.io/viberdb/ru/codes/) - коды и флаги в таблицах
- [Запросы](https://mbutov.github.io/viberdb/ru/queries/) - типовые образцы запросов для `sql`
- [Версии Viber](https://mbutov.github.io/viberdb/ru/versions/) - поддерживаемые версии Viber, их схемы и переходы
- Для агентов: [llms.txt](https://mbutov.github.io/viberdb/ru/llms.txt)

[Документация невыпущенной версии](https://mbutov.github.io/viberdb/dev/ru/) (ветка master).

## Как сделано

viberdb написан преимущественно ИИ-агентами (Claude Code с моделью Opus) под моим руководством.
[Как я работаю](https://mbutov.github.io/ru/agents/).

## Лицензия

[MIT](LICENSE)
