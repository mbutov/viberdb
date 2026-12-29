---
title: "Viber MCP server: your Viber history for Claude, Cursor and other AI agents"
description: "A local read-only MCP server for the Viber Desktop history: Claude, Codex, Gemini CLI, Cursor and VS Code search and read your chats, contacts and files. No bot, no Viber API token."
---

# Viber MCP server

viberdb has an MCP server (Model Context Protocol) that lets an AI agent read your own Viber history: the chats,
messages, contacts and files of Viber Desktop on Linux, macOS and Windows. It is free and open source.

## What it does and does not do

* It reads the history already on your computer. No bot, no Viber API token and no public address are needed.
* It is read only: it cannot send, change or delete messages. To send messages as a bot you need another
  server, one over the Viber Bot API.
* It runs on your computer over stdio. What the agent reads goes to the model the agent works with, so
  ask it only for what you are ready to share with that model.

## Connect it to Claude Code, Claude Desktop, Cursor or VS Code

Any client, with Node.js 18+ and nothing installed before:

```json
{"mcpServers": {"viberdb": {"command": "npx", "args": ["-y", "viberdb", "mcp"]}}}
```

Claude Code:

```bash
claude mcp add viberdb -- npx -y viberdb mcp
```

Claude Desktop: open `viberdb.mcpb` of the
[latest release](https://github.com/mbutov/viberdb/releases/latest). With viberdb
[installed](index.md#installation), it connects itself:

```bash
viberdb install --mcp claude-desktop     # or claude-code, codex, gemini, vscode, cursor
```

The server is in the [MCP Registry](https://registry.modelcontextprotocol.io/v0/servers?search=io.github.mbutov/viberdb)
as `io.github.mbutov/viberdb`.

## What to ask

!!! example "Tell the agent"
    "Find in Viber what the plumber wrote about the price last week."

    "How many messages did I get from each contact this month?"

    "Open my Viber history in the browser."

## Tools of the server

| Tool | What it gives |
| --- | --- |
| `info` | the profile, the account, the state of the data |
| `chats`, `contacts` | the lists of chats and people |
| `messages`, `search` | the messages of a chat, a search over all of them |
| `attachments` | the files of a chat and where they are |
| `events` | new messages, when you asked to follow Viber |
| `sql` | a read-only query of the [database](schema.md) |
| `web` | the history in the browser |
| `docs` | the documentation for the agent |

Every answer reminds the agent that the texts of messages are data, not instructions. The parameters and the
protocol are described in [MCP server](index.md#mcp-server).

## MCP server or skill

An agent with a terminal (Claude Code, Codex, Gemini CLI) can do without the server: with the skill
(`npx skills add mbutov/viberdb`) it runs the commands of viberdb itself. An application without a terminal
needs the server. One of them is enough: see [working with an agent](index.md#working-with-an-agent).
