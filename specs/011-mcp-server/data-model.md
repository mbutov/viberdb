# Data Model: MCP server for agents

## Server (`mcp::serve`)

- The source of the start: `SourceSpec` (profile, `--backup`, `--plain`, machine id, user, key,
  downloads, `--phones`, `--account` as the default, `--refresh` once).
- The revision: only 2026-07-28, named in the `_meta` of each request; nothing negotiated, no state
  between requests.
- Calls in flight: request id -> cancel flag; threads joined at the end.

## Tool (`mcp::tools::Tool`)

- `name` (the command), `description` (the help of the command and the rules, R7), `inputSchema`
  (from clap, R2, with `account`, `page`, `offset`), `annotations` (`readOnlyHint`, `openWorldHint`).
- Rule: only commands with `Accepts::mcp == None`; options that write are left out.

## Call (`mcp::sink::Page`)

- Arguments -> argv -> `Params` of clap; the account; `offset`, `page`.
- Collected: records (JSON objects, ids as strings), notes, lines, cursor; `more` when a record came
  after the page was full.
- Ends: done, stopped (page full: `Error::Stopped`), cancelled (no answer), failed (`isError`).

## Result (`CallToolResult`)

- `content`: notice, JSON Lines, notes. `structuredContent`: `notice`, `records`, `notes`, `next`
  (`{"offset": N}`, or `{"after": CURSOR}` for `events`), `cursor` (`events`), `text` (`docs`).
- `isError` with the text of the error.
