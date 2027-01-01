# Contract: the HTTP interface of `viberdb web`

Every route but `GET /` with `?key=` and the login of the network mode needs the session cookie `vdb`, a
`Host` the server accepts and, when present, an `Origin` equal to `http://<host>` (research R5). A refused
request: `403`, `text/plain`, "access refused: open the link viberdb printed", no data; `GET /` without a session (not from
another site, not in the network mode): `403` with the page `enter.html`, how to get in; it and the login page get
`app.css`, `favicon.svg` and `logo.svg` without a session.

Every response carries the headers of research R5 (CSP, `nosniff`, `same-origin` referrer, `no-store` except for the avatars, no CORS).

| Method and path | Answer |
| --- | --- |
| `GET /?key=SECRET` | right key: `303 /` with `Set-Cookie: vdb_PORT=...` (the service: `Max-Age` of 400 days); wrong key: `403`, with a valid session `303 /` |
| `GET /?code=CODE` | a one-time code (the link the browser is opened with, 10 minutes): as the key, once |
| `GET /proof?nonce=N` | HMAC-SHA256(secret, `proof:N`) in hex: a viberdb process checks that the server holds the secret without sending it; no cookie, refused with `Origin` or `Sec-Fetch-Site` |
| `GET /code?nonce=N&mac=M` | M = HMAC-SHA256(secret, `code:N`), N = `<ms>-<random>` of the last 10 s, never seen before: `<proof> <code>`; else `403` |
| `GET /` | the page (`text/html`); the service sets the cookie again, for 400 days from now |
| `GET /assets/<name>` | a carried file: `app.css`, `*.js` (fixed names; anything else `404`) |
| `GET /api/tools` | `{"tools": [...]}`: the MCP tool list (names, descriptions, input schemas) |
| `POST /api/call/<tool>` | body: the JSON arguments of the MCP tool (`account`, `offset`, `page` too); answer: `{"records", "next", "notes"}` or `{"error"}` (data-model.md) |
| `GET /api/state[?since=T]` | the state of the backup (data-model.md); with `since`, waits up to 60 s for `changed > T`, or until the client closes the connection (so do the calls) |
| `GET /file/<chat>/<message>[?thumb=1]` | the file (or thumbnail) of that message, streamed; `404` when the history names none or it is missing |
| `GET /avatar/chat/<id>`, `GET /avatar/contact/<id>` | the avatar image, the last one the copy of the config kept when the profile has none; `404` when there is none at all; with `?n=N`, the N-th avatar the backup copy kept (User Story 10); `Cache-Control: private, max-age=600` and `Vary: Cookie`, also on the `404`; `no-store` in the network mode |
| `GET /api/avatars/chat/<id>`, `GET /api/avatars/contact/<id>` | `{"avatars": [{"n", "added"}]}`: the avatars the backup copy kept besides the one `/avatar/...` gives now, each picture (md5) once, oldest first (the source when it is a copy, else the copy of the config; none without one); `n` counts all the kept ones; with `"saved": "<time added>"` when `/avatar/...` gives the last one kept because the profile has none |
| `GET /contacts.vcf`, `GET /contacts.csv` | the file `contacts -o` writes, as a download: the address book, with `all=1` everyone Viber knows; `grep=TEXT`; `id=ID`, this person, in the address book or not (the file is named after them); `photos=1` (vCard); `404` when nobody goes into it, `400` for an `id` that is no number |
| `POST /api/export` | body: a form (`application/x-www-form-urlencoded`) with `chat` (repeatable), `since`, `until`, `deleted`, and `id` (optional, 32 hex digits the page made at random); answer: `application/zip` streamed, `Content-Disposition: attachment; filename="<chat or chats>-<period>.zip"`. An export that cannot be made: with `id`, `204`, so the browser stays on the page, which shows the error of `/api/export/<id>`; without it, `400` or `500` with the error as text. A file that cannot be read once the archive is on its way ends the connection without the last chunk |
| `GET /api/export/<id>` | how far the export posted with this `id` is: `{"phase": "open"}`, `{"phase": "messages" or "pages", "chat", "chats", "done", "of", "files"}` (chat `chat` of `chats`, `done` of its `of` messages, 0 while they are read, `files` found so far), `{"phase": "download", "done", "of"}` (files written), and the ends `{"phase": "done"}`, `{"phase": "stopped"}` (the browser went away or cancelled), `{"phase": "failed", "error"}`; `404` for an id nobody posted. The last 32 exports are remembered, the ended ones forgotten first |
| `POST /api/export/<id>/stop` | cancels the export of this `id`: it ends at its next step, in the middle of a file too, and the connection of the download closes without the last chunk; answer: its state, `{"phase": "stopped"}` or the end it had already; `404` for an id nobody posted |
| `GET /`, `POST /` without a session | network mode only: the login page; a right password sets the cookie and `303 /` (the browser keeps what the address names after `#`), a wrong one waits (R11) and shows the page again; `POST /login` does the same, `GET /login` gives `303 /` |

Limits: request line and headers 16 KB, body 64 KB, 32 connections at once, 30 s to send a request.
Methods other than `GET`, `HEAD`, `POST`: `405`. Unknown paths: `404`.

The tools a page may call are the MCP tools (`cmd::accepts(name).mcp` is none); writing commands and
writing options are not tools, so the API cannot write (FR-005).
