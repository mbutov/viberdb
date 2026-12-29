# <img src="docs/en/assets/logo.svg" alt="viberdb" height="72">

[![Release](https://img.shields.io/github/v/release/mbutov/viberdb)](https://github.com/mbutov/viberdb/releases/latest)
[![test](https://github.com/mbutov/viberdb/actions/workflows/test.yml/badge.svg)](https://github.com/mbutov/viberdb/actions/workflows/test.yml)
[![License](https://img.shields.io/github/license/mbutov/viberdb)](LICENSE)
[![npm](https://img.shields.io/npm/v/viberdb)](https://www.npmjs.com/package/viberdb)
[![MCP Registry](https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fregistry.modelcontextprotocol.io%2Fv0%2Fservers%3Fsearch%3Dio.github.mbutov%2Fviberdb%26version%3Dlatest&query=%24.servers%5B0%5D.server.version&label=MCP%20Registry&prefix=v)](https://registry.modelcontextprotocol.io/v0/servers?search=io.github.mbutov/viberdb&version=latest)
[![skills.sh](https://www.skills.sh/b/mbutov/viberdb)](https://www.skills.sh/mbutov/viberdb)
[![Context7](https://img.shields.io/badge/Context7-docs-blue)](https://context7.com/mbutov/viberdb)
[![Documentation](https://img.shields.io/badge/docs-mbutov.github.io-blue)](https://mbutov.github.io/viberdb/)

[![English](https://img.shields.io/badge/lang-English-blue)](README.md)
[![Русский](https://img.shields.io/badge/lang-Русский-lightgrey)](README.ru.md)

Read-only command line access to the local history of Viber Desktop on Linux, macOS (Apple Silicon)
and Windows: chats, messages, contacts and received files, as text, TSV or JSON Lines - for people,
scripts and AI agents. It decrypts the encrypted `viber.db` itself, without Viber or its libraries;
it cannot send messages and never writes into the Viber profile.

## The history in the browser

![The web interface of viberdb: the chats on the left, a family group with a photo and a message deleted in Viber on the right (made-up data)](docs/en/assets/web.png)

`viberdb web` shows the history in the browser: the chats, the messages with their replies, reactions, calls
and files, a search over every chat, the card of a person, the export of a chat, and with a backup copy the
messages deleted in Viber. The server runs on this computer and only reads.

- Windows: download [viberdb-windows-x86_64.exe](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)
  and double-click it.
- Any system: `viberdb install` once (below), then the "viberdb" shortcut in the menu of programs, or
  `viberdb web` in a terminal.

## Download

The latest release:

- [Linux x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64)
- [macOS Apple Silicon](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64)
- [Windows x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)

On Linux:

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb chats --limit 20
./viberdb --format json messages "Family" --last 50
```

On macOS the same with `viberdb-macos-arm64`, on Windows with `viberdb-windows-x86_64.exe`;
`viberdb install` makes it a command, `viberdb uninstall` removes it and the cache with the decrypted copies.

## Agents

Tell an agent with a terminal (Claude Code, Codex, Gemini CLI):

```text
Install viberdb as described in https://mbutov.github.io/viberdb/llms.txt and connect its skill.
```

It installs viberdb and its skill. Or by hand:

```text
/plugin install viberdb --marketplace mbutov/viberdb    # Claude Code: the skill and the MCP server
npx skills add mbutov/viberdb                           # the skill for other agents (skills.sh)
npx -y viberdb mcp                                      # the MCP server for any client (Node.js 18+)
```

Claude Desktop: `viberdb.mcpb` of the [latest release](https://github.com/mbutov/viberdb/releases/latest).
An installed viberdb: `viberdb install --skill`, `viberdb install --mcp claude-desktop` (codex, gemini,
vscode, cursor, claude-code). The server is `io.github.mbutov/viberdb` in the MCP Registry.

## Documentation

- [Home](https://mbutov.github.io/viberdb/) - what viberdb does, privacy, troubleshooting
- [Installation](https://mbutov.github.io/viberdb/install/) - every system, new versions, the supported versions of Viber
- [Usage](https://mbutov.github.io/viberdb/usage/) - the commands with examples
- [Web interface](https://mbutov.github.io/viberdb/web/) - the history in the browser
- [Backup copy](https://mbutov.github.io/viberdb/backup/) - the copy, the service, bringing the history back into Viber
- [Profiles and copies](https://mbutov.github.io/viberdb/profiles/) - another account or computer, moving the history
- [Working with an agent](https://mbutov.github.io/viberdb/agents/) - the rules and the MCP server
- [Decrypt viber.db](https://mbutov.github.io/viberdb/decrypt-viber-db/), [export Viber chats](https://mbutov.github.io/viberdb/export-viber-chats/),
  [Viber MCP server](https://mbutov.github.io/viberdb/viber-mcp-server/) - step by step
- [Versions](https://mbutov.github.io/viberdb/changes/) - the history of versions
- [Keys](https://mbutov.github.io/viberdb/keys/) - the key of `viber.db` and where it comes from
- [Database](https://mbutov.github.io/viberdb/schema/) - the tables of the Viber database
- [Codes](https://mbutov.github.io/viberdb/codes/) - the codes and flags in the tables
- [Queries](https://mbutov.github.io/viberdb/queries/) - typical query samples for `sql`
- [Viber versions](https://mbutov.github.io/viberdb/versions/) - the supported Viber versions, their schemas and transitions
- For agents: [llms.txt](https://mbutov.github.io/viberdb/llms.txt)

[The documentation of the unreleased version](https://mbutov.github.io/viberdb/dev/) (the master branch).

## How it is built

viberdb is written mostly by coding agents (Claude Code with Claude Opus) under my direction.
[How I work](https://mbutov.github.io/agents/).

## License

[MIT](LICENSE)
