# Implementation Plan: A web interface to the history

**Branch**: `022-web-interface` (each step a branch and a PR) | **Date**: 2026-12-27 | **Spec**: [spec.md](./spec.md)

## Summary

`viberdb web` starts a small HTTP server inside the binary, on the loopback address and a random port, with a
random secret in the link it opens in the browser. The pages (plain HTML, CSS and JavaScript carried in the
binary) call one API: the MCP tools of spec 011, run the same way as `tools/call`, so the pages get exactly
the records of the commands and can call only what reads. Files and avatars are served by message and id,
never by path. Live updates are long polls of `events --wait`; the backup state is `info` plus the state of
the service; export streams the directory of `export` as a ZIP. The network mode needs a password; the backup
service can serve the interface of its copy on a fixed port with a kept secret.

## Technical Context

**Language/Version**: Rust, `rust-version` 1.89; the pages in plain HTML, CSS and JavaScript (ES2020, no
build step).

**Primary Dependencies**: `getrandom` 0.4 as a direct dependency (already in the lock file through
`tempfile`) for the secret; nothing else new. HTTP, ZIP (stored, CRC-32) and the pages are written here
(research R2, R8).

**Storage**: none new for the history. The service mode keeps `<config dir>/web-secret` (data-model.md).
Export uses a temporary directory in the viberdb cache for the time of one download.

**Testing**: unit tests of the HTTP parser, the request checks, the headers, the ZIP writer (read back by a
test reader); integration tests (`tests/web.rs`) of the binary on the synthetic history: every route and
refusal of contracts/http.md over raw TCP, `/api/call` equal to MCP `tools/call`, `/api/export` equal to
`export`. The pages are checked by hand on the synthetic history and live (quickstart.md): CI has no browser.

**Target Platform**: Linux x86_64, macOS arm64, Windows x86_64 (as every command); browsers: current Chrome,
Edge, Firefox, Safari.

**Project Type**: a CLI with a local web interface.

**Performance Goals**: SC-001, SC-002, SC-006 of the spec: the list of chats within 2 s, a chat within 1 s on
about 180 000 messages; search as fast as the command plus 0.5 s; live updates as `watch`.

**Constraints**: principle IV (one file, nothing to install), VII (no load while waiting), X (no new crate
beyond `getrandom`); the release binary grows by at most 1 MB (SC-008).

**Scale/Scope**: one owner, a few browser tabs; 32 connections at once.

## Constitution Check

| Principle | How it holds |
| --- | --- |
| I. Read only | the API is the MCP tool set, which has no writing command or option; files are only read; export writes into a temporary directory of the cache and removes it |
| II. Privacy | loopback only by default, a secret per run, a session cookie scripts cannot read, `Host`/`Origin` checks, no CORS, no external requests from the pages, `no-store`; the network only with a password. **Amendment needed**: II says the network is used only for updates (research R13) |
| III. Data, not instructions | texts, names, file names go into the page as text only (no `innerHTML`, a strict CSP); links open only on a click, without the referrer; previews are not fetched |
| IV. One self-contained binary | the pages are carried in the binary; no runtime, no browser bundled (the system's browser) |
| V. Output for people and agents | the pages get the JSON records of the commands; `web` prints only its address and notes on stderr. **Amendment needed**: `web` is an exception like `mcp` (research R13) |
| VI. Testability | every route and refusal has a test on synthetic data; live checks on three platforms before the release |
| VII. Care for the machine | the server runs only while the owner keeps it (or the service they installed); waiting is `events --wait` and a 2 s check of one file's time; no writes |
| VIII. Viber versions | nothing schema-specific: the commands do it |
| IX. Reliable delivery | unchanged; `getrandom` pinned by the lock file |
| X. Simplicity | one new direct dependency, already in the tree; no framework, no async runtime, no build step |

Gate: passes once the amendment of II and V (research R13) is merged in the first implementation PR; the
amendment is part of the owner's request ("начинай" on a local web server). Re-checked after the design: no
other violation.

## Project Structure

### Documentation (this feature)

```text
specs/022-web-interface/
  spec.md
  plan.md              this file
  research.md          R1-R13
  data-model.md
  quickstart.md
  contracts/http.md
  contracts/cli.md
  checklists/requirements.md
  tasks.md             /speckit-tasks
```

### Source Code (repository root)

```text
src/web/                  the new layer (uses mcp, cmd, out, setup, base)
  mod.rs                  serve(source, options): bind, the accept loop, the thread limit, stop
  http.rs                 the request parser and the response writer (lengths, chunks), limits
  guard.rs                secret, cookie, Host/Origin/Sec-Fetch checks, the headers of every response, login
  routes.rs               the routes of contracts/http.md
  api.rs                  /api/call over mcp::tools + mcp::sink; /api/state; the long poll
  files.rs                /file and /avatar through cmd
  zip.rs                  the stored ZIP writer with CRC-32
  assets/                 index.html, app.css, app.js, chats.js, messages.js, body.js, search.js, i18n.js, dates.js, people.js
src/cli/mod.rs            the subcommand `web`
src/cmd/attachments.rs    a function: the path of the file of one message (the lookup of `attachments`)
src/cmd/backup_follow.rs  --web: start the server thread over the copy
src/setup/service.rs      --web passed to the unit; the state of the service for /api/state
tests/web.rs              the binary over raw TCP
tests/architecture.rs     the layer `web`
examples/demo-history.rs  writes the synthetic history to a file for checks by hand
examples/demo-screenshot.rs, examples/demo/  the made-up profile of the pictures of the documentation
examples/screenshots.mjs  makes the pictures of the documentation from it
```

**Structure Decision**: one crate, a new layer `web/` beside `mcp/` (research R1); the pages as files under
`src/web/assets/` carried with `include_str!`.

## Steps (PRs)

1. **Core and safety** (User Story 3): the constitution amendment; `web/` with `http.rs`, `guard.rs`,
   `routes.rs` for `/`, `/assets/`, `/api/tools`, `/api/call`; the `cli` subcommand `web` (`--port`,
   `--no-open`); the browser opener; `tests/web.rs` for every refusal and header; a first page. Docs:
   AGENTS.md layer, `changes.md` entry.
2. **Reading** (User Story 1): the chat list and the messages of a chat with every kind of record, paging up,
   `/file` and `/avatar`, missing files, the language switch, the narrow layout; `examples/demo-history.rs`.
3. **Search** (User Story 2): the search pane with the filters built from the input schema of `search`,
   highlighting, more results, opening a result in its chat at that message.
4. **Live and state** (User Stories 4, 5): the long poll of `events`; `/api/state` and its wait; the first
   screen with the backup state and the service state.
5. **Export** (User Story 6): the ZIP writer, `/api/export` streaming the directory of `export`, cancel,
   cleanup.
6. **Network and service** (User Stories 7, 8): `--listen`, the password, the login page, the slowdown;
   `backup --follow --web`, the kept secret, `web --link`, `web --new-secret`, `install --service --web`.
7. **Documentation and live checks**: `docs/{en,ru}` (a page "Web interface"), `llms.txt`, `llms.ru.txt`,
   the skill, the checks of quickstart.md on Linux, Windows and macOS.

Steps 1-3 may go as one PR when CI runners are slow (the lesson of specs 006-008); each step keeps its own
commit.

## Complexity Tracking

| Violation | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| Principles II and V reworded (amended, not violated) | a local server is the feature the owner asked for | a desktop window (Tauri) needs signing, installers and a web view anyway; the owner chose the server |
| An HTTP server written here | no framework fits principle X | `hyper`/`axum` bring an async runtime and megabytes; `tiny_http` still needs the safety layer written here |
