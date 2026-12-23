# Contract: `viberdb mcp`

## Start

```sh
viberdb mcp                                  # the default profile and account
viberdb --backup /backup/viber mcp           # a backup copy
viberdb --plain history.db --phones mcp      # a plain copy, phones of everyone
```

The global options (`--profile`, `--account`, `--machine-id`, `--user`, `--key`, `--downloads`,
`--plain`, `--backup`, `--refresh`, `--phones`) are given here, in the settings of the agent, and
cannot be changed by tools (FR-008). Claude Code: `claude mcp add viberdb -- viberdb mcp`; a
`mcpServers` entry: `{"viberdb": {"command": "viberdb", "args": ["mcp"]}}`.

## Protocol

- stdio, JSON-RPC 2.0, one message per line.
- Modern 2026-07-28: `server/discover`; every request with
  `_meta["io.modelcontextprotocol/protocolVersion"]`; other versions: error -32022 with
  `data.supported`.
- Legacy 2025-11-25, 2025-06-18, 2025-03-26, 2024-11-05: `initialize` -> the version the client asked
  for (or 2025-11-25), `capabilities.tools`, `serverInfo`, `instructions`.
- `ping`, `tools/list`, `tools/call`, `notifications/cancelled`.

## Tools

`info`, `chats`, `contacts`, `messages`, `search`, `attachments`, `sql`, `events`, `docs`: the
parameters of the command (long option names with `_`, positionals by name), and `account`, `page`
(1-1000, default 100), `offset`. `attachments` has no `copy_to`.

## Result

```json
{"content": [{"type": "text", "text": "<notice>"}, {"type": "text", "text": "<JSON Lines>"}],
 "structuredContent": {"notice": "...", "records": [ ... ], "notes": [], "next": {"offset": 100}},
 "isError": false}
```

- Records as `--format json` of the command; `token`, `reply_to`, `edit_of` as strings.
- `events`: `cursor` (the cursor to pass next), `next: {"after": CURSOR}` when `limit` events came.
- `docs`: `text`.
- Errors: `isError: true`, the text of the error.
