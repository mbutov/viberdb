# viberdb

[![Release](https://img.shields.io/github/v/release/mbutov/viberdb)](https://github.com/mbutov/viberdb/releases/latest)
[![test](https://github.com/mbutov/viberdb/actions/workflows/test.yml/badge.svg)](https://github.com/mbutov/viberdb/actions/workflows/test.yml)
[![License](https://img.shields.io/github/license/mbutov/viberdb)](LICENSE)
[![Context7](https://img.shields.io/badge/Context7-docs-blue)](https://context7.com/mbutov/viberdb)
[![Documentation](https://img.shields.io/badge/docs-mbutov.github.io-blue)](https://mbutov.github.io/viberdb/)

[Русская версия](README.ru.md)

Read-only command line access to the local history of Viber Desktop on Linux, macOS (Apple Silicon)
and Windows: chats, messages, contacts and received files, as text, TSV or JSON Lines - for people,
scripts and AI agents. It opens a snapshot of the encrypted `viber.db` with the SQLite driver of
Viber itself; it cannot send messages and never writes into the Viber profile.

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb chats --limit 20
./viberdb --format json messages "Family" --last 50
```

On macOS take `viberdb-macos-arm64`, on Windows `viberdb-windows-x86_64.exe`; `viberdb install`
makes it a command, `viberdb uninstall` removes it and the cache with the decrypted copies.

**Documentation: <https://mbutov.github.io/viberdb/>** - installation, commands, working with an
agent, profiles from other machines, privacy, [the key](https://mbutov.github.io/viberdb/keys/),
[the database](https://mbutov.github.io/viberdb/schema/), [versions](https://mbutov.github.io/viberdb/changes/).
For agents: [llms.txt](https://mbutov.github.io/viberdb/llms.txt); for agents that change the code:
[AGENTS.md](AGENTS.md).

The Viber libraries are downloaded from the Viber CDN on the user's machine; they are not part of
this project and are not redistributed.

## How it is built

viberdb is written mostly by coding agents (Claude Code with Claude Opus) under my direction: I set
the tasks, prepare the context, define the checks, and review the result. The checks are part of
the repository: tests, clippy with warnings as errors, and CI on Linux, macOS and Windows;
`AGENTS.md` holds the rules the agents work by. How I work this way:
[Building with coding agents](https://mbutov.github.io/agents/).

## License

[MIT](LICENSE)
