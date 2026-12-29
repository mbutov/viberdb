---
title: "How to decrypt and open viber.db (Viber Desktop database)"
description: "How to open an encrypted viber.db when SQLite says 'file is not a database': decrypt the Viber Desktop database on Linux, macOS and Windows into a plain SQLite file, also from another computer."
---

# How to decrypt and open viber.db

Viber Desktop keeps the history in `viber.db`, an SQLite database. Newer versions encrypt it (SQLite
Encryption Extension), so `sqlite3`, DB Browser for SQLite and DBeaver say "file is not a database" or ask
for a password. No password of yours opens it: Viber makes the key itself, from the id of the machine and its
own settings. viberdb, a free open source program, finds the key and decrypts your own database.

## Where viber.db is

| System | File |
| --- | --- |
| Linux | `~/.ViberPC/<phone>/viber.db` |
| macOS | `~/Library/Application Support/ViberPC/<phone>/viber.db` |
| Windows | `%APPDATA%\ViberPC\<phone>\viber.db` |

`config.db` in the directory above is needed too: a part of the key comes from it. The newest messages may
still be in `viber.db-wal` next to the database.

## Decrypt viber.db on the same computer

[Download viberdb](index.md#installation), or run it once with Node.js 18+ as `npx viberdb`. Then:

```bash
viberdb info                          # the profile found, the account, whether the key fits
viberdb decrypt -o viber-plain.db     # a plain SQLite copy
```

`viber-plain.db` opens in DB Browser for SQLite, DBeaver, `sqlite3` or Python without a password. Viber may
stay open, and its own files are not changed. The copy has the whole history in the clear: keep it private.

## Decrypt a viber.db copied from another computer

The key belongs to the machine where Viber wrote the database, so the file alone is not enough. Take from that
machine, with Viber closed:

* `config.db` and the directory `<phone>` with `viber.db` and `viber.db-wal`, placed as they were;
* the id of the machine:

| System | Where the id is |
| --- | --- |
| Linux | `cat /etc/machine-id` |
| macOS | `ioreg -rd1 -c IOPlatformExpertDevice`, the value `IOPlatformUUID` |
| Windows | `reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid` |

```bash
viberdb --profile ./copy --machine-id <id> decrypt -o viber-plain.db
```

The system of the copy does not matter: a database from Windows opens on Linux or macOS. A database that
began in an older Viber may have a key made of the user instead of the machine: then pass `--user`
([both schemes of the key](keys.md)).

## Read the messages without decrypting by hand

viberdb reads the history itself, a decrypted file is only for other tools:

```bash
viberdb chats                         # the list of chats
viberdb messages "Alice" --last 50    # the last messages of a chat
viberdb search "invoice"              # a search over all chats
viberdb sql "select count(*) from Messages"
```

The [tables](schema.md) and [ready queries](queries.md) are described here; the chats can be
[exported to HTML](export-viber-chats.md).

## When no key fits

* The system was reinstalled after Viber wrote the database: the old machine id is needed.
* `config.db` is from another profile, or the account was activated again: take both files of the same time.
* The database is from a phone: viberdb reads only the history of Viber Desktop.

More in [when nothing fits](keys.md#when-nothing-fits).
