# viberdb

[![Release](https://img.shields.io/github/v/release/mbutov/viberdb)](https://github.com/mbutov/viberdb/releases/latest)
[![test](https://github.com/mbutov/viberdb/actions/workflows/test.yml/badge.svg)](https://github.com/mbutov/viberdb/actions/workflows/test.yml)
[![License](https://img.shields.io/github/license/mbutov/viberdb)](LICENSE)
[![Context7](https://img.shields.io/badge/Context7-docs-blue)](https://context7.com/mbutov/viberdb)
[![Документация](https://img.shields.io/badge/документация-mbutov.github.io-blue)](https://mbutov.github.io/viberdb/ru/)

[English version](README.md)

Доступ из командной строки, только на чтение, к локальной истории Viber Desktop на Linux, macOS
(Apple Silicon) и Windows: чаты, сообщения, контакты и полученные файлы - текстом, TSV или JSON Lines,
для людей, скриптов и ИИ-агентов. Программа открывает снимок зашифрованной `viber.db` драйвером SQLite
из самого Viber; отправлять сообщения она не умеет и ничего не пишет в профиль Viber.

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb chats --limit 20
./viberdb --format json messages "Семья" --last 50
```

На macOS берите `viberdb-macos-arm64`, на Windows - `viberdb-windows-x86_64.exe`; `viberdb install`
делает его командой, `viberdb uninstall` удаляет её и кэш с расшифрованными копиями.

**Документация: <https://mbutov.github.io/viberdb/ru/>** - установка, команды, работа с агентом,
профили с других машин, приватность, [ключ](https://mbutov.github.io/viberdb/ru/keys/),
[база](https://mbutov.github.io/viberdb/ru/schema/), [версии](https://mbutov.github.io/viberdb/ru/changes/).
Для агентов: [llms.txt](https://mbutov.github.io/viberdb/llms.txt); для агентов, которые меняют код:
[AGENTS.md](AGENTS.md).

Библиотеки Viber скачиваются с CDN Viber на машине пользователя; они не входят в проект и не
распространяются.

## Как сделано

Код viberdb пишут преимущественно ИИ-агенты (Claude Code с моделью Opus) под моим руководством:
я ставлю задачи, готовлю контекст, задаю проверки и принимаю результат. Проверки входят в
репозиторий: тесты, clippy с предупреждениями как ошибками, CI на Linux, macOS и Windows; правила
для агентов - в `AGENTS.md`. Как я так работаю:
[Разработка с ИИ-агентами](https://mbutov.github.io/ru/agents/).

## Лицензия

[MIT](LICENSE)
