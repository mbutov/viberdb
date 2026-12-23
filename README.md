# <img src="docs/en/assets/logo.svg" alt="viberdb" height="72">

[![Release](https://img.shields.io/github/v/release/mbutov/viberdb)](https://github.com/mbutov/viberdb/releases/latest)
[![test](https://github.com/mbutov/viberdb/actions/workflows/test.yml/badge.svg)](https://github.com/mbutov/viberdb/actions/workflows/test.yml)
[![License](https://img.shields.io/github/license/mbutov/viberdb)](LICENSE)
[![Context7](https://img.shields.io/badge/Context7-docs-blue)](https://context7.com/mbutov/viberdb)
[![Documentation](https://img.shields.io/badge/docs-mbutov.github.io-blue)](https://mbutov.github.io/viberdb/)

[![English](https://img.shields.io/badge/lang-English-blue)](README.md)
[![Русский](https://img.shields.io/badge/lang-Русский-lightgrey)](README.ru.md)

Read-only command line access to the local history of Viber Desktop on Linux, macOS (Apple Silicon)
and Windows: chats, messages, contacts and received files, as text, TSV or JSON Lines - for people,
scripts and AI agents. It decrypts the encrypted `viber.db` itself, without Viber or its libraries;
it cannot send messages and never writes into the Viber profile.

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

## Documentation

- [Home](https://mbutov.github.io/viberdb/) - installation, commands, backup copy, working with an agent, the MCP server,
  profiles from other machines, privacy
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
