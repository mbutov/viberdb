---
description: "How to open an encrypted viber.db, export Viber Desktop chats, back up and move the Viber history to a new computer, search all messages, and let an AI agent read them - with viberdb."
---

# Frequently asked questions

Short answers to what people ask about the history of Viber Desktop; each one links to the details on
the [main page](index.md).

## How do I install viberdb?

Download the binary of the platform from the [releases](https://github.com/mbutov/viberdb/releases):
it runs without installation, and `viberdb install` makes it a command. Or let an agent with a
terminal (Claude Code, Codex, Gemini CLI) do it; tell it:

```text
Install viberdb as described in https://mbutov.github.io/viberdb/llms.txt and connect its skill.
```

See [installation](index.md#installation).

## How do I open an encrypted viber.db ("file is not a database")?

Newer Viber versions encrypt the history database `viber.db` (SQLite Encryption Extension), so DB Browser
for SQLite, DBeaver and `sqlite3` say "file is not a database" or ask for a password. viberdb finds the
key on the machine the profile belongs to and reads the database without Viber running:

```bash
viberdb chats                         # the chats of the profile of this user
viberdb decrypt -o viber-plain.db     # a plain SQLite copy for other tools
```

A copy from another machine needs that machine's id (`--machine-id`): see
[how to decrypt viber.db](decrypt-viber-db.md).

## How do I export Viber Desktop chats?

`viberdb export "Alice" -o ./alice` writes the chat as HTML pages that open in any browser, with the
received files and the messages as JSON Lines. See
[how to export Viber chats](export-viber-chats.md).

## How do I back up the Viber Desktop history?

Viber has no backup on a computer: the history lives only in the profile. `viberdb backup DIR` makes a
copy of the history and of the received files, and `viberdb install --service backup DIR` keeps it up to
date in the background. The copy keeps what Viber deleted, such as messages the other side deleted for
everyone, with a mark. See [backup copy](index.md#backup-copy).

## How do I move the Viber history to a new computer?

`viberdb decrypt -o viber-plain.db` on the old computer, then put the file in place of `viber.db` of the
same account on the new one: Viber encrypts it with the key of the new machine. It works across Linux,
macOS and Windows. See [moving the history into another Viber](index.md#moving-the-history-into-another-viber).

## How do I search all my Viber messages on the computer?

`viberdb search "invoice"` searches every chat; `--forms` finds other forms of the words (Russian and
English), `--fuzzy` words with typos, `--regex` a pattern; `--chat`, `--from` and `--since` narrow it.
See [search](index.md#search).

## Can I see a message the other side deleted?

Only if it was in a backup copy before it was deleted: Viber removes the text from its own database.
The backup copy keeps such messages with their text and a mark, and `viberdb --backup DIR search
--deleted` lists them.

## Where does Viber Desktop keep the history?

In the profile of the user: `~/.ViberPC` on Linux, `~/Library/Application Support/ViberPC` on macOS,
`%APPDATA%\ViberPC` on Windows; the messages are in `<phone>/viber.db`, received files in
`ViberDownloads`.

## How can an AI agent read my Viber history?

An agent with a terminal (Claude Code, Codex, Gemini CLI) needs only the skill:
`viberdb install --skill` or `npx skills add mbutov/viberdb`, and the agent runs the commands of
viberdb itself. Applications without a terminal (Claude Desktop, Cursor, VS Code) need the MCP
server: `viberdb install --mcp claude-desktop` or `viberdb.mcpb` of a release. One of them is
enough, not both. See [working with an agent](index.md#working-with-an-agent) and
[Viber MCP server](viber-mcp-server.md).

## Which Viber versions does it read?

Viber Desktop 13.3 to 29.x on Linux, macOS (Apple Silicon) and Windows: every schema of the database
they leave. See [Viber versions](versions.md).

## Is it safe? Does it send my history anywhere?

viberdb only reads: it never writes into the Viber profile and cannot send, change or delete messages.
It goes to the network only to check for a new version of itself. Decrypted copies stay on the machine,
private to the user. See [privacy](index.md#privacy).
