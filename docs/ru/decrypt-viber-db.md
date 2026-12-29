---
title: "Как расшифровать и открыть viber.db (база Viber на компьютере)"
description: "Как открыть зашифрованную viber.db, если SQLite пишет 'file is not a database': расшифровать базу Viber Desktop в Linux, macOS и Windows в обычный файл SQLite, в том числе с другого компьютера."
---

# Как расшифровать и открыть viber.db

Viber на компьютере хранит историю в `viber.db`, базе SQLite. Новые версии её шифруют (SQLite Encryption
Extension), поэтому `sqlite3`, DB Browser for SQLite и DBeaver пишут "file is not a database" или просят
пароль. Ваши пароли к ней не подойдут: ключ Viber составляет сам, из идентификатора машины и своих настроек.
viberdb, бесплатная программа с открытым кодом, находит ключ и расшифровывает вашу собственную базу.

## Где лежит viber.db

| Система | Файл |
| --- | --- |
| Linux | `~/.ViberPC/<телефон>/viber.db` |
| macOS | `~/Library/Application Support/ViberPC/<телефон>/viber.db` |
| Windows | `%APPDATA%\ViberPC\<телефон>\viber.db` |

Нужен и `config.db` из каталога выше: из него берётся часть ключа. Самые новые сообщения могут ещё быть в
`viber.db-wal` рядом с базой.

## Расшифровать viber.db на том же компьютере

[Скачайте viberdb](index.md#установка) или запустите один раз через Node.js 18+ как `npx viberdb`. Затем:

```bash
viberdb info                          # найденный профиль, аккаунт, подошёл ли ключ
viberdb decrypt -o viber-plain.db     # обычная копия SQLite
```

`viber-plain.db` открывается без пароля в DB Browser for SQLite, DBeaver, `sqlite3` или Python. Viber можно не
закрывать, его файлы не меняются. В копии вся переписка открытым текстом: не выкладывайте её никуда.

## Расшифровать viber.db с другого компьютера

Ключ привязан к машине, на которой Viber записал базу, поэтому одного файла мало. Возьмите с той машины,
закрыв на ней Viber:

* `config.db` и каталог `<телефон>` с `viber.db` и `viber.db-wal`, расположив их так же;
* идентификатор машины:

| Система | Где взять идентификатор |
| --- | --- |
| Linux | `cat /etc/machine-id` |
| macOS | `ioreg -rd1 -c IOPlatformExpertDevice`, значение `IOPlatformUUID` |
| Windows | `reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid` |

```bash
viberdb --profile ./copy --machine-id <идентификатор> decrypt -o viber-plain.db
```

Система, откуда взята копия, не важна: база из Windows открывается в Linux и macOS. У базы, начатой в старой
версии Viber, ключ может быть составлен из пользователя, а не из машины: тогда передайте `--user`
([обе схемы ключа](keys.md)).

## Прочитать сообщения, не расшифровывая вручную

viberdb читает историю сам, расшифрованный файл нужен только другим программам:

```bash
viberdb chats                         # список чатов
viberdb messages "Алиса" --last 50    # последние сообщения чата
viberdb search "счёт"                 # поиск по всем чатам
viberdb sql "select count(*) from Messages"
```

Здесь же описаны [таблицы](schema.md) и [готовые запросы](queries.md); чаты можно
[выгрузить в HTML](export-viber-chats.md).

## Если ключ не подошёл

* Систему переустановили после того, как Viber записал базу: нужен прежний идентификатор машины.
* `config.db` из другого профиля, или аккаунт активировали заново: возьмите оба файла одного времени.
* База с телефона: viberdb читает только историю Viber Desktop.

Подробнее - [если ничего не подходит](keys.md#если-ничего-не-подходит).
