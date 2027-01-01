# Research: A web interface to the history

## R1. Where the server lives

- **Decision**: a new layer `web/`, an entry beside `mcp/` and `cli/`: it may use `mcp`, `cmd`, `out`, `setup`,
  `base` (as `cli` does, without `cli`). `cli` gets the subcommand `web` and hands the source to
  `web::serve`, as it does for `mcp`. `backup --follow --web` starts the same server in a thread of the
  follow loop (R10).
- **Rationale**: the server needs exactly what the MCP server needs: the reading commands as functions from
  parameters to records. `tests/architecture.rs` gets the new layer.
- **Alternatives**: a part of `cli` (mixes argv and HTTP); a part of `mcp` (another protocol, another entry).

## R2. HTTP without a framework

- **Decision**: a small HTTP/1.1 server on `std::net::TcpListener`: a thread per connection with a limit of
  32 at once, `GET`, `HEAD` and `POST` only, a request line and headers up to 16 KB, a body up to 64 KB,
  timeouts of 30 s for reading a request, `Connection: close` after each response except the long-poll of
  R4 (no keep-alive: the pages make few requests). Responses with a length or, for a stream (a file, the
  export archive), `Transfer-Encoding: chunked`.
- **Rationale**: principle X (a dependency only if a requirement needs it) and IV; the needs are small: no
  TLS (loopback; the network mode warns, R11), no HTTP/2, a handful of routes. About 400 lines with tests.
- **Alternatives**: `tiny_http` (adds crates, still needs the security layer); `hyper`/`axum` with `tokio`
  (megabytes, an async runtime the rest of viberdb does not use).

## R3. The API is the MCP tools

- **Decision**: `POST /api/call/<tool>` with the JSON arguments of the MCP tool of the same name answers
  `{"records": [...], "next": OFFSET|null, "notes": [...]}`. The call is parsed by `mcp::tools::parse` and
  run with the page sink of `mcp::sink`, exactly as an MCP `tools/call`: the same parameters, the same
  records, the same paging, the same set of commands. `GET /api/tools` gives the tool list (the pages build
  their filter forms from the input schemas, so a new option of `search` shows up without a new page).
- **Rationale**: FR-015 (the records of the commands, stable fields) and FR-005 (only reading) hold by
  construction: the MCP tool set already excludes writing commands and writing options (the allowlist `PARAMS`,
  `accepts(..).mcp`). One code path for two front ends.
- **Alternatives**: hand-made REST routes per command (a second mapping of the parameters to keep in step).

## R4. Live updates

- **Decision**: long polling of the `events` tool: the page keeps the cursor and calls
  `events` with `after` and `wait` (60 s); an empty answer is followed by the next call. With a backup copy
  as the source (where `events` refuses), `GET /api/state?since=T` waits up to 60 s for the manifest of the
  copy to change (its modification time, checked every 2 s) and answers when it does.
- **Rationale**: FR-010 with the existing `events --wait` (it already waits without load, principle VII);
  no Server-Sent Events or WebSocket code.
- **Alternatives**: Server-Sent Events (a stream per page, needs its own heartbeat and reconnection);
  WebSocket (a framing protocol to implement).

## R5. Safety of the loopback server

- **Decision**:
  - The secret: 32 bytes of the system random source (`getrandom` 0.4, already in the lock file through
    `tempfile`) in hex. A run of `web` makes one; the service keeps one (R10).
  - The link: `http://127.0.0.1:PORT/?key=SECRET`. A request with the right key gets
    `Set-Cookie: vdb=<sha256(secret) in hex>; HttpOnly; SameSite=Strict; Path=/` and `303` to `/`.
    The cookie is derived from the secret, so a new secret ends every session and the service keeps its
    sessions across restarts.
  - Every request: the cookie (or the key) compared in constant time; `Host` equal to the address and port
    the server listens on (`127.0.0.1:PORT`, `localhost:PORT`, `[::1]:PORT`, or the `--listen` address);
    `Origin`, when present, equal to `http://` + that host; `Sec-Fetch-Site: cross-site` refused. A refused
    request gets `403` with a short text and no data.
  - Every response: `Content-Security-Policy: default-src 'self'; img-src 'self' blob: data:;
    style-src 'self'; script-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'`,
    `X-Content-Type-Options: nosniff`, `Referrer-Policy: same-origin`, `Cache-Control: no-store` (the
    history is not cached by the browser; only the avatars, and the answer that there is none, are kept for 10
    minutes: `private, max-age=600` with `Vary: Cookie`, not in the network mode), no `Access-Control-*` headers. Not `no-referrer`: with it a browser
    sends `Origin: null` with a plain form post (the export), and the `Origin` check refuses it.
- **Rationale**: FR-003, FR-004, User Story 3. The `Host` check stops DNS rebinding; `Origin` and
  `SameSite=Strict` stop other sites from making the browser call the server; the CSP stops scripts that a
  text might smuggle in, together with R6.
- **Alternatives**: a token in every API call from the page (the cookie is simpler and not readable by
  scripts); a Unix socket (browsers do not open them).

## R6. The pages

- **Decision**: one `index.html`, one `app.css`, a few JavaScript modules (`app.js`, `chats.js`,
  `messages.js`, `search.js`, `i18n.js`), plain modern JavaScript without a framework or a build step,
  carried in the binary with `include_str!` (as the documentation is) and served from `/assets/`. The data of
  the history goes into the page only through `textContent` and attributes set by the DOM API; no
  `innerHTML` with data. A list of 1 000+ messages is rendered in portions as the owner scrolls (R2 of the
  existing `messages --before`/`--limit` paging through the tool's `offset`). The texts of the interface
  in English and Russian in `i18n.js`; the language from `navigator.languages`, switchable, remembered in
  `localStorage`. The layout: two panes on a wide screen, one at a time on a narrow one.
- **Rationale**: FR-012, FR-014, FR-018, FR-019; no Node or bundler in the build (principle IV); the
  budget of SC-008 (the pages are expected at 60-100 KB).
- **Alternatives**: a framework (needs a build step and grows the binary); server-rendered HTML (live
  updates and search filters then need the same logic twice).

## R7. Files and avatars

- **Decision**: `GET /file/<chat>/<message>[?thumb=1]` finds the file of that message by the `attachments`
  rules (the same lookup as `attachments --chat C`, through a function of `cmd::attachments` that gives the
  path of one message) and streams it with the content type of its extension, `Content-Disposition: inline`
  for images, audio and video, `attachment` otherwise, with the file name of the message. `GET
  /avatar/chat/<id>` and `/avatar/contact/<id>` serve the avatar the export uses (`history::avatars`
  through `cmd`). No path ever comes from the request.
- **Rationale**: FR-008 and the edge case "no other file of the disk can be requested": the server serves
  only a path the history resolves for a message or an avatar.
- **Alternatives**: serving a folder (any file in it would be reachable).

## R8. Export as a download

- **Decision**: `POST /api/export` with the arguments of `export` (chats, period, options) runs the export
  into a fresh private temporary directory inside the viberdb cache, but writes there only what it generates
  (pages, JSON Lines, `export.json`, the marker). The files of messages and the avatars are not copied: the
  file writer of the export (`export::files::Store`) lists them as (name in the export, where the file is),
  and the ZIP writer reads both kinds, sorted by name. Stored entries, no compression: the files are mostly
  media already compressed; CRC-32 written here, ZIP64 records when the archive or an entry exceeds 4 GB. The
  directory is removed after the download, also when the browser cancels (the connection closes); while the
  export is being prepared the server looks at the connection five times a second,
  between messages and between pages, and stops when it is closed. The archive name: the chat name (or
  "chats") and the period.
- **A file read twice**: a stored entry has its CRC before the data, so each file is read once for the CRC and
  once for the archive. The files are those of the history, not copies, so one may change in between: the
  second reading is checked, and a difference ends the download as a broken one instead of giving an archive
  with a wrong file. A file that cannot be opened fails the export before the first byte, as its copy would.
- **Progress**: the page puts a random id into the form and asks `GET /api/export/<id>` until the export ends;
  the form is still a plain post, so the browser downloads the answer itself. On an error the post with an id
  is answered `204`: the browser stays where it is and the page shows the error. The states are kept in
  memory, 32 at most (as many as connections, so a running export is never forgotten).
- **Cancel**: the button of the page posts `/api/export/<id>/stop`, which marks the export stopped; the preparation
  looks at the mark at every step, the archive at every write. Cancelling the download in the browser still works.
- **Rationale**: FR-013 (the same contents as `export`, nothing left behind); no compression library
  needed. The command itself is reused, so the pages and JSON Lines are those of `export`; the disk holds no
  second copy of the files (#283).
- **Alternatives**: deflate through `flate2` (in the lock file through `ureq`, but compression gains little
  on media); exporting into a folder the owner names (the browser cannot choose folders on the server side);
  hard links instead of a list (not across file systems, and the cache often is on another one); making the
  archive first and giving a link to it (the server would keep archives nobody takes); `fetch` and a blob in
  the page (the whole archive in the memory of the browser); a hidden frame for the post (the
  `frame-ancestors 'none'` of every answer).

## R9. The state of the backup

- **Decision**: `GET /api/state` gives the records of `info` for the backup copy (`--backup` source, or the
  copy of the installed service, or the one in the config), the state of the service
  (`setup::service` asks the system: `systemctl --user is-active`, `launchctl`, the Windows task), and a flag
  "behind" when the copy is older than a day and the profile has a newer message (`info` of the profile).
- **Rationale**: FR-011 with the existing reports; nothing new is computed.

## R10. The service serves it

- **Decision**: `backup DIR --follow --web [--port N]` starts the server over `--backup DIR` in a thread of
  the follow loop, on `127.0.0.1` and port N (default 8423, an unassigned port), with the secret in
  `<config dir>/web-secret` (made on first use, mode 0600). `viberdb web --link` prints the link with that
  secret and port; `viberdb web --new-secret` writes a new one (a running service reads the file again on
  the next request whose key does not match). `install --service --web` puts `--web` into the unit.
- **Rationale**: FR-017; a bookmark keeps working across restarts because the secret and port are fixed.
- **The session** (FR-034): the cookie has `Max-Age` of 400 days (browsers cut longer ones), set again with every `GET /`,
  so the bookmark needs no secret and one synced bookmark serves several computers. The value stays derived from the
  secret: nothing is kept per browser, `--new-secret` ends them all. The cookie lies in the profile of the browser, which
  the system keeps as private as the copy itself. Browsers send a cookie to every port of a host; `SameSite=Strict`
  keeps it from requests other sites start.
- **Alternatives**: the same secret on every computer (by hand, and the secret goes into the synced bookmarks); a secret
  derived from the account (the same everywhere, but anyone who knows the number has it); no secret on loopback (other
  users of the computer and pages of other sites would get in).

## R11. The network mode

- **Decision**: `--listen ADDRESS:PORT` with a non-loopback address requires a password from
  `VIBERDB_WEB_PASSWORD` or `--password-file FILE` (not an argument value). The server then shows a login
  page instead of using the link key; the password is compared as sha256 of a per-run random salt and the
  text, in constant time; after the n-th wrong password in a row, from any address, no password is checked
  for 1, 2, 4 ... up to 30 seconds (the request is answered at once, not slept in, so tries in parallel
  neither get through nor hold the 32 connections, and nothing is kept per address). The Host is an IP
  literal or a name of this computer (`localhost`, the hostname, its first part, that with `.local`) on the
  port: another name pointing here (DNS rebinding) would make a foreign page same-origin with the server. stderr warns that the history is reachable from the network unencrypted and suggests a VPN or
  an ssh tunnel. A prompt for the password is not offered in the first version.
- **Rationale**: FR-016, User Story 7; the password never shows in the process list.

## R12. Opening the browser

- **Decision**: `xdg-open` on Linux, `open` on macOS, `explorer` on Windows (the same way `docs` would
  open a page), started detached; a failure is a note on stderr, the server keeps running (edge case).
  The browser gets `/?code=CODE`, a code that opens one session and expires in 10 minutes, not the secret:
  the command lines of the opener and of the browser are seen by other users of the computer. A server
  already running gives the code to a request signed with the secret (`/code`); `viberdb web` checks that a
  server is alive by `/proof` (a keyed hash of a nonce), so the secret never goes to another program that
  may hold the port.

## R13. The constitution

- **Decision**: amend principle II: "viberdb uses the network only to check for a new version of the program
  and to download it, and to serve its web interface (`viberdb web`): to the owner's browser on this machine,
  and to other machines only when the owner asks, with a password." Amend principle V: "The exceptions are
  `viberdb mcp` ... and `viberdb web`, whose pages get the records in the same form as JSON Lines." Add the
  layer `web` to the Constraints line on layers (through `AGENTS.md`). The amendment goes into the first
  implementation PR, before the code that needs it.
- **Rationale**: Governance asks for an amendment rather than an exception in a spec.
