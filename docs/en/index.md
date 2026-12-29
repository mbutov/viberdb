---
title: "Read, search, export and back up the Viber Desktop history"
description: "Read, search, export and back up the local history of Viber Desktop (Linux, macOS, Windows) from the command line or an AI agent: open the encrypted viber.db, move the history to a new computer."
---

# viberdb { .viberdb-logo }

Read-only command line access to the local history of Viber Desktop on Linux, macOS (Apple Silicon)
and Windows: chats, messages, contacts and received files, as text, TSV or JSON Lines - for people,
scripts and AI agents.

Viber keeps the history in `<profile>/<phone>/viber.db`, an SQLite database encrypted with SQLite
SEE. viberdb derives the key, decrypts the database itself and works on a decrypted copy in its private
cache, which it brings up to date page by page before every command. The live database of a running
Viber is only read as bytes: never opened with SQLite, locked or modified.

viberdb cannot send messages and never writes into the Viber profile.

## The history in the browser

![The web interface of viberdb: the chats on the left, a family group with a photo and a message deleted in Viber on the right (made-up data)](assets/web.png)

`viberdb web` shows the history in the browser: the chats, the messages with their replies, reactions, calls
and files, a search over every chat, the card of a person, the export of a chat, and with a backup copy the
messages deleted in Viber. The server runs on this computer and only reads. More in
[Web interface](web.md).

- Windows: download [viberdb-windows-x86_64.exe](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)
  and double-click it.
- Any system: [install](install.md) viberdb, then open the "viberdb" shortcut in the menu of programs, or
  run `viberdb web` in a terminal.

## Documentation

- [Installation](install.md){ #installation }: every system, [checking a download](install.md#checking-a-download){ #checking-a-download },
  [new versions](install.md#new-versions){ #new-versions }, [what it needs](install.md#what-it-needs){ #what-it-needs }
- [Usage](usage.md){ #usage }: the [commands](usage.md#commands){ #commands }, [search](usage.md#search){ #search },
  [members](usage.md#members){ #members }, [message records](usage.md#message-records){ #message-records },
  [statistics](usage.md#statistics){ #statistics }, [calls](usage.md#calls){ #calls },
  [following Viber](usage.md#following-viber){ #following-viber }, the [address book](usage.md#address-book){ #address-book },
  [attachments](usage.md#attachments){ #attachments }, [links](usage.md#links){ #links },
  [export of chats](usage.md#export-of-chats){ #export-of-chats }
- [Web interface](web.md){ #web-interface }: the history in the browser, also from a phone at home
- [Backup copy](backup.md){ #backup-copy }: a copy that keeps deleted messages, the service, merging copies,
  [bringing the history back into Viber](backup.md#bringing-the-history-of-a-backup-copy-back-into-viber){ #bringing-the-history-of-a-backup-copy-back-into-viber }
- [Profiles and copies](profiles.md){ #profiles-and-copies }: another account or computer,
  [moving the history into another Viber](profiles.md#moving-the-history-into-another-viber){ #moving-the-history-into-another-viber }
- [Working with an agent](agents.md){ #working-with-an-agent }: the rules and the [MCP server](agents.md#mcp-server){ #mcp-server }
- [Frequently asked questions](faq.md) and the [history of versions](changes.md)
- For `sql`: the [database](schema.md), its [codes](codes.md), [query samples](queries.md),
  [Viber versions](versions.md) and the [key of viber.db](keys.md)

## Privacy

Decrypted copies contain the whole message history. The cache (`~/.cache/viberdb`,
`~/Library/Caches/viberdb`, `%LOCALAPPDATA%\viberdb`) is private to the user (0700 / 0600 on Linux and
macOS, the user's ACL on Windows): one copy per account, `<phone>.db`, with `<phone>.db.json` and
`<phone>.lock` (and `<phone>.db.pages`, the hashes of the pages of a database without nonces). Before a command viberdb compares the pages of the copy with those of `viber.db` and its
WAL and rewrites only the pages that changed; when nothing changed, nothing is written. The key is never
printed or stored. `viberdb uninstall` removes the cache.

A backup copy (`backup DIR`) holds the history unencrypted as well, private to the user;
`uninstall` does not touch it.

viberdb goes to the network only to check for a new version of itself and to download it
([new versions](install.md#new-versions), `upgrade`).

## Troubleshooting

* `viberdb info` shows the profile, the accounts, the key scheme, the cache and the error.
* "no key opened": a profile from another machine needs its machine id (`--machine-id`).
* "...; the data may lag behind": the answer comes from the previous decrypted copy - Viber changed
  the database during five reads in a row ("Viber kept writing"), another viberdb kept reading the
  copy for over 5 seconds, or on Windows a rebuilt copy could not replace the one open in another
  viberdb. Run the command again.
* `--refresh` builds the decrypted copy anew.

## How it is built

viberdb is written mostly by coding agents (Claude Code with Claude Opus) under my direction.
[How I work](https://mbutov.github.io/agents/).

## Development

* `cargo build --release`, `cargo test` (the smoke test runs on the local profile and does nothing
  where there is none), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.
* Releases: one tag `X.Y.Z` builds viberdb for every platform.
* `AGENTS.md` in the repository describes the code for coding agents.

License: [MIT](https://github.com/mbutov/viberdb/blob/master/LICENSE).
