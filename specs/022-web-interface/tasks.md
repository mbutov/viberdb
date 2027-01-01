# Tasks: A web interface to the history

**Input**: [spec.md](./spec.md), [plan.md](./plan.md), [research.md](./research.md),
[data-model.md](./data-model.md), [contracts/http.md](./contracts/http.md), [contracts/cli.md](./contracts/cli.md),
[quickstart.md](./quickstart.md)

**Tests**: required (constitution VI): every route, refusal and header has a test on synthetic data. Each step
is a PR with its docs (en, ru), `llms.txt`, `llms.ru.txt`, the skill, `changes.md`.

## Phase 1: Setup

- [x] T001 Amend the constitution (research R13): principle II (the web interface as a use of the network the
  owner asks for), principle V (`web` an exception like `mcp`), the version line and the Sync Impact note in
  `.specify/memory/constitution.md`; the layer `web` in `AGENTS.md` (Code) and in `tests/architecture.rs`
  (may use mcp, cmd, out, setup, base)
  The amendment went as its own PR (#245, the Governance rule); the layer is in this step.
- [x] T002 Add `getrandom = "0.4"` to `Cargo.toml` (already in `Cargo.lock` through `tempfile`); create
  `src/web/mod.rs` with an empty `serve` and the module in `src/main.rs`
- [x] T003 [P] `examples/demo-history.rs`: write the synthetic history of `tests/support/history.rs` (29.x) to a
  file given as the argument, for the checks by hand of quickstart.md

## Phase 2: Foundational (blocks every story)

- [x] T004 `src/web/http.rs`: parse a request (method, path, query, headers, body) with the limits of
  contracts/http.md (16 KB head, 64 KB body, 30 s); write a response with a length or chunked; `405`/`404`/
  `400`; unit tests for each limit and malformed input
- [x] T005 `src/web/guard.rs`: the secret and cookie of data-model.md (`Server run.secret`, `Server run.cookie`);
  the checks of research R5 (cookie or key in constant time, `Host` against `Server run.hosts`, `Origin`,
  `Sec-Fetch-Site`); the headers of every response (CSP, `nosniff`, `same-origin` referrer, `no-store`, no CORS);
  unit tests for each refusal and each header
- [x] T006 `src/web/mod.rs`: `serve(source, options)`: bind (`Server run.address`, loopback, `--port` or 0),
  print the link on stderr, the accept loop with at most 32 connection threads (`Server run.calls`), stop on
  Ctrl+C or a signal (`base::interrupt`) with the secret dropped and the port freed (states of data-model.md)
- [x] T007 `src/web/routes.rs`: `GET /?key=` (cookie, `303 /`), `GET /`, `GET /assets/<name>` from the
  carried files (fixed names), everything else through the guard first
- [x] T008 `src/web/api.rs`: `GET /api/tools` (`mcp::tools::list`), `POST /api/call/<tool>`
  (`mcp::tools::parse` + the page sink of `mcp::sink`, answer of data-model.md "API answer"; errors as
  `{"error"}` with 400/500)
- [x] T009 `src/cli/mod.rs`: the subcommand `web` with `--port`, `--no-open` (contracts/cli.md); the browser
  opener of research R12 in `src/setup/` (a failure is a note); exit codes 0/1
- [x] T010 `tests/web.rs`: start the binary on the synthetic history with `--no-open --port 0`, read the link
  from stderr; raw TCP: every refusal of contracts/http.md (no cookie, wrong key, wrong `Host`, foreign
  `Origin`, `Sec-Fetch-Site: cross-site`) gets `403` and no data; the headers on every route; `/api/call/chats`
  equal to the MCP `tools/call` of `chats`; a writing option (`attachments copy_to`) refused; stop by signal
  gives 0

**Checkpoint**: User Story 3 (only the owner can see it) is done and tested; the pages can call every tool.

## Phase 3: User Story 1 - Read the history in the browser (P1)

**Goal**: the list of chats and the messages of a chat with every kind of record. **Independent test**: the
synthetic profile shows its three chats and every kind of message of the direct chat in place (spec US1).

- [x] T011 [P] [US1] `src/cmd/attachments.rs`: a function giving the path of the file (or thumbnail) of one
  message by the `attachments` rules; unit test with a found, a thumbnail-only and a missing file
- [x] T012 [US1] `src/web/files.rs`: `GET /file/<chat>/<message>[?thumb=1]` and `GET /avatar/chat|contact/<id>`
  (research R7): content type by extension, `inline`/`attachment`, `404` when the history names no file;
  `tests/web.rs`: a file served, a missing one `404`, a path in the URL never read
- [x] T013 [P] [US1] `src/web/assets/index.html`, `app.css`, `app.js`: the shell (two panes, one on a narrow
  screen), keyboard focus order, the fetch helper of `/api/call` that renders only with `textContent`
- [x] T014 [P] [US1] `src/web/assets/i18n.js`: the texts in English and Russian, the language from the
  browser, the switch remembered in `localStorage`
- [x] T015 [US1] `src/web/assets/chats.js`: the list of chats (name, kind, avatar, time, preview, newest
  first), the filter by name or phone, `--all` on request
- [x] T016 [US1] `src/web/assets/messages.js`: the messages of a chat with every field of the `messages`
  records (quotes, reactions, edits, pins, calls, contacts, links without fetched previews, files and
  thumbnails, deleted marks with time), older messages in portions on scrolling up, missing files shown as
  missing, links opened on click in a new tab with `rel="noopener noreferrer"`
- [x] T017 [US1] `tests/web.rs`: `/` and every asset served with the right type; the assets contain no
  `innerHTML` and no `http://`/`https://` address but the documentation link (a test over the carried texts)
  The last-message preview of FR-006: `chats --preview` (fields `preview`, `preview_type`; off by default, so
  agents' chat lists do not grow message texts), 0.15 s -> 0.5 s for 412 chats of the work copy (release).

**Checkpoint**: MVP: `viberdb web` reads the history safely.

## Phase 4: User Story 2 - Search everything (P1)

**Goal**: one search field, the filters of `search`, results opening their chat. **Independent test**: each
filter gives the messages of `viberdb search` with the same options, in the same order.

- [x] T018 [US2] `src/web/assets/search.js`: the field, the filters built from the input schema of the
  `search` tool (`/api/tools`), highlighted matches, "more" by `offset`, plain-language messages for no
  matches and a wrong regular expression
- [x] T019 [US2] `src/web/assets/messages.js`: open a chat at a message (the `messages` tool around its time
  or token), highlighted, scrolling both ways
- [x] T020 [US2] `tests/web.rs`: `/api/call/search` with each filter equal to the command's JSON Lines (SC-005)

## Phase 5: User Story 4 - New messages appear by themselves (P2)

**Goal**: live updates without reloading. **Independent test**: a message, an edit and a deletion added to
the synthetic database appear on the open page.

- [x] T021 [US4] `src/web/assets/app.js`: the long poll of the `events` tool with `after` and `wait` (research
  R4), the cursor kept, new messages appended (a "jump down" notice when scrolled up), edits and deletions
  changed in place, the chat moved to the top of the list
- [x] T022 [US4] `tests/web.rs`: `/api/call/events` with `wait` answers when a row is added to the database
  and not before; the server idle for 10 s uses no measurable CPU (the time of the process)

## Phase 6: User Story 5 - Is my history safe? (P2)

**Goal**: the first screen shows the backup state. **Independent test**: a copy with the service off shows its
last update, counts and the command that starts the service.

- [x] T023 [US5] `src/setup/service.rs`: the state of the backup service (running, stopped, not installed) for
  each platform; unit tests of the parsing of each answer
- [x] T024 [US5] `src/web/api.rs`: `GET /api/state[?since=T]` (data-model.md "State answer": `source`,
  `accounts`, `service`, `behind`, `changed`), the wait on the manifest time (research R4, R9); test in
  `tests/web.rs`
- [x] T025 [US5] `src/web/assets/app.js`: the first screen with the state, "behind" and the command to start
  the service; refreshed by the wait of `/api/state` when the source is a copy

## Phase 7: User Story 6 - Take a chat away (P2)

**Goal**: an archive of what `export` writes. **Independent test**: the archive of a chat and a period equals
the directory `viberdb export` writes for them.

- [x] T026 [P] [US6] `src/web/zip.rs`: a stored ZIP writer with CRC-32 and ZIP64 records past 4 GB, streaming
  to a writer; unit tests reading the archive back (entries, sizes, CRC)
- [x] T027 [US6] `src/web/api.rs`: `POST /api/export` (research R8): the export into a temporary directory in
  the cache, streamed as the archive with the file name of contracts/http.md, the directory removed after the
  download and on a closed connection
- [x] T028 [US6] `src/web/assets/messages.js`: the export dialog (chats, period), progress and cancel
- [x] T029 [US6] `tests/web.rs`: the archive equals the `export` directory; no temporary directory left after a
  full and after a cancelled download
- [x] T062 [US6] `src/web/assets/chats.js`, `messages.js`: several chats in one archive (the owner's request of
  2026-12-28): "Export several chats" over the list ticks chats, the main pane shows their names and the export
  form; `tests/web.rs`: the archive of two chats equals the `export` directory

## Phase 8: User Story 7 - Look from another device at home (P3)

**Goal**: network access only with a password. **Independent test**: a non-loopback `--listen` refuses to
start without a password and asks for it with one.

- [x] T030 [US7] `src/cli/mod.rs`, `src/web/guard.rs`: `--listen`, `--password-file`, `VIBERDB_WEB_PASSWORD`;
  the refusal and the warning of contracts/cli.md; `Server run.password` and `Server run.failures` of
  data-model.md (salted hash, constant-time compare, the wait of research R11 per client address)
- [x] T031 [US7] `src/web/routes.rs`, `src/web/assets/`: `GET`/`POST /login` (contracts/http.md); the login
  page in both languages
- [x] T032 [US7] `tests/web.rs`: no password -> exit 1; with one: `/` without a session goes to the login, a
  wrong password waits, the right one gives a session

## Phase 9: User Story 8 - The service serves it too (P3)

**Goal**: a bookmark that keeps working. **Independent test**: `backup --follow --web` serves the copy on a
fixed port with a kept secret across restarts.

- [x] T033 [US8] `src/web/guard.rs`: the secret file of data-model.md ("Secret file": 64 hex digits, mode 0600,
  made on first use), read again when a key does not match; `viberdb web --link`, `web --new-secret` in
  `src/cli/mod.rs`
- [x] T034 [US8] `src/cmd/backup_follow.rs`: `--web [--port N]` (default 8423) starts the server over the copy
  in a thread; `src/setup/service.rs`: `install --service --web` passes it to the unit
- [x] T035 [US8] `tests/web.rs`: two runs of `backup --follow --web` give the same link; after
  `web --new-secret` the old cookie gets `403`

Notes on Phases 5, 6 and 9 (2026-12-27): the state of the service comes from `info` (its `service` record), not
a new function of `setup/service.rs`; the service's server is started by `cli` (the `cmd` layer cannot use
`web`), with `[backup] web` and `web_port` read like `dir` and `every`; `install --service --web` writes the keys,
not a new argument of the unit. Found on the way: `install --service` and `uninstall --service` replaced the
whole `[backup]` table (the chat filter of spec 021 went with it); now `config::set_keys` changes only the keys
of the service. A plain copy is not followed (it does not change, `events` does not wait on it).

## Phase 9b: User Story 9 - Which viberdb is this, and update it (P2)

- [x] T039 [US9] `src/web/about.rs`: `GET /api/about` (version, site, newer release, npm), a due check started
  in a thread; `POST /api/upgrade` (the `upgrade` command, then the restart of FR-022)
- [x] T040 [US9] `src/web/mod.rs`: the restart in place: the listener dropped, the new binary started with the
  same arguments, port and secret (`VIBERDB_WEB_SECRET`, never passed to the browser), waited for
- [x] T041 [US9] `src/web/assets/`: the favicon and logo of `docs/en/assets`, the version and the site link in
  the header, the notice and the confirm-then-update button, the reload when the new version answers
- [x] T042 [US9] `tests/web.rs`: the icons and `/api/about` served; the upgrade itself checked live (it needs
  a newer release)

- [x] T043 [US9] `src/web/instance.rs`: one server per source (FR-024): the record in `<cache>/web/`, the
  check that the recorded server answers its key, the record removed by the server that wrote it; the
  session cookie per port (`guard.rs`); the chosen language in a cookie shared by every port (`i18n.js`);
  tests: the same source again opens the running server, two servers at once keep their sessions

## Phase 9c: shortcuts and the tray (the owner's decisions of 2026-12-27, specs/ideas.md)

- [x] T044 `src/setup/shortcut.rs`: the shortcut of each system (FR-025), made by `install`, removed by
  `uninstall`; the icon of Linux from the carried `docs/en/assets/icon.svg`; unit test of the three texts;
  `tests/service.rs`: install puts it, uninstall takes it
- [x] T045 `src/web/mod.rs`: `--idle MINUTES` (the time of the last request; the console of Windows dropped);
  `tests/web.rs`: `--idle 0` ends a server nobody asks
- [x] T046 `src/web/tray.rs`: the tray icon of Windows (FR-026), started with the service's server, taken away
  by `cli` at the end; checked by `cargo check` and `clippy` for `x86_64-pc-windows-gnu` (Rust 1.89 and the
  newest) in docker; the live check on the VM is T038
  Live on the VM (Windows 11, Viber 29.9.2, 2026-12-27, the build of #250): `install` made the Start menu link
  (target, `web --idle 10`, the icon of viberdb.exe, a minimized window); `install --service backup DIR --web`
  ran the task, the log named the web interface at 127.0.0.1:8423, `web --link` gave the kept link; the tray
  showed the icon of viberdb (hidden by Windows 11 behind the arrow, as every new icon), its menu "Open the
  archive" / "Stop the backup"; "Stop the backup" ended the process ("stopped" in the log, `web --link` then
  says the service does not serve it). "Open the archive" and a click opened nothing: `explorer.exe` drops a
  URL with a query; fixed with `rundll32 url.dll,FileProtocolHandler`, which opened the keyed link: the page
  showed the chats and the state of the copy ("the backup service is running").
- [x] T047 macOS icon of the application: `Contents/Resources/viberdb.icns` made of the carried `mcpb/icon.png`
  (512x512, type `ic09`); the archive of carried files holds bytes now (`files::bytes`)
- [x] T048 `src/web/assets/dates.js`: a date field in the language of the page for the export and search
  forms (FR-012). The date input of the browser speaks the language of the browser (Chrome ignores the lang
  of the page: the owner saw an English calendar on the Russian page, 2026-12-28), and the search had plain
  text fields with "YYYY-MM-DD". A text field (DD.MM.YYYY in Russian, YYYY-MM-DD in English, either read),
  a month calendar with the names of `Intl` (the week from Monday in Russian), a hidden field with
  YYYY-MM-DD; a wrong date stops the form. Checked in headless Chrome, ru and en

## Phase 9e: User Story 11 - Find it and start it (P1; the owner's request of 2026-12-28)

- [x] T057 [US11] `src/cli/mod.rs`, `src/base/platform.rs` (`own_console`): no command on Windows with a console
  of its own runs the arguments of the shortcut; otherwise the error names `viberdb web` first
  (`tests/golden/help/none.text`); FR-029
- [x] T058 [US11] `src/cmd/install.rs`, `src/setup/update.rs`: how to open the history after `install` and
  `upgrade` (the new binary's `install` puts the shortcut, its output is not shown: `upgrade` names it); the one
  line of the first command in a terminal, `<cache>/web-told` (FR-030). Checked in a pseudo-terminal (`script`)
- [x] T059 [P] [US11] `README.md`, `README.ru.md`, `docs/en/index.md`, `docs/ru/index.md`: the web interface near
  the top with a picture of synthetic data (FR-031): `docs/<lang>/assets/web.png`, shot in headless Chrome from
  `examples/demo-screenshot.rs` (a made-up family and a few chats, en and ru); `npm/viberdb/README.md` names
  `npx viberdb web`
- [x] T060 [P] [US11] `skills/viberdb/SKILL.md`, `llms.txt`, `llms.ru.txt`, `src/mcp/`: the agent starts it; the
  MCP tool `web` (FR-032): `src/mcp/web.rs` runs `viberdb [the source] web --idle 10` as a process of its own,
  its stderr into `<cache>/web/mcp-web.log`, and answers with the link (`SourceSpec::args` names the source
  again); `tests/mcp.rs` checks the link, the same one on a second call, and stops the server by its record;
  `mcpb/manifest.json` lists it

## Phase 9f: User Story 12 - The address book (P2; the owner's request of 2026-12-29)

- [x] T061 [US12] `src/cmd/contacts.rs` (`download`), `src/web/contacts.rs`: `GET /contacts.vcf`, `/contacts.csv`;
  `tests/web.rs` compares them with `contacts -o`
- [x] T062 [US12] `src/web/assets/contacts.js`, `people.js`: the address book, the `tel:` link and the vCard of the
  card; `tests/web-js/contacts.test.mjs`
- [x] T063 [US10] `web_files::earlier`: the avatar now and repeated pictures are not among the kept ones;
  `backup/files.rs`: the same picture downloaded again is not kept twice
- [x] T064 [US10] `src/web/files.rs` (`shown`), `people.js`: without an avatar in the profile the last one the copy
  kept is shown, and named so; `tests/backup.rs`, `tests/web-js/contacts.test.mjs`

## Phase 9d: User Story 10 - Who is this person? (P2; the owner's request of 2026-12-28)

- [x] T049 [US10] `src/web/mod.rs`, `src/web/service.rs`: the server reads with `phones` on (FR-028); the API
  test compares with the command run with `--phones` (#258)
- [x] T050 [US10] `src/cmd/contacts.rs`: `--id ID` (one contact; a golden case `contacts-id`)
- [x] T051 [US10] `src/cmd/web_files.rs` `kept_avatars`, `src/web/files.rs`: `GET /api/avatars/<what>/<id>` and
  `/avatar/<what>/<id>?n=N` from the backup copy (`api::copy_source`: the source, else the copy of the config);
  `tests/backup.rs` checks them on a copy where Alice changed the avatar
- [x] T052 [US10] `src/web/assets/people.js`: the card and the members in a dialog; the name of the chat and the
  author in a group open them (`messages.js`). Checked in headless Chrome, ru and en, on a synthetic copy with
  three avatars of one contact: the card, the kept avatars, the members, also former, joins and leaves, the card
  from a member and from an author
- [x] T053 [US10] `src/web/assets/people.js`: a click on the big photo of a card or of the members of a group
  shows the avatar in its own size in a dialog over it (its size in pixels, a link to the file); the members show
  the avatars of the group with the kept ones. Checked in headless Chrome, ru and en
- [x] T054 [US10] `src/web/assets/people.js`: "Back" in the card opened from the members (or from a join or
  leave): the members come back as they were left (the nodes kept, the toggles and the scroll); a card still
  loading does not come over them; its class is `people-back`, since `.back` is hidden on a wide screen. Checked
  in headless Chrome, ru and en (the button measured visible)
- [x] T055 [US10] `src/web/assets/people.js`: a click on a kept avatar shows it in its full size too (it no
  longer goes to the big place); the viewer steps through the avatar now and the kept ones, newest first, by its
  arrow buttons and the arrow keys, with "N / M". Checked in headless Chrome, ru and en
- [x] T056 `tests/web.rs`: every key of `i18n.js` once per language, the same keys in en and ru, every literal
  `t("key")` of the scripts with its text (the link of the avatar viewer had taken `open_file` a second time, so
  the link of a file without a name read "Open the file"; now `photo_file`); the check of what the pages run
  covers every carried script and page
- [x] T061 [US10] `src/web/assets/messages.js`: each name of who reacted is a button that opens their card
  (`openSender`, as the author of a message). Checked in headless Chrome on `examples/demo-screenshot.rs`

## Phase 10: Polish and cross-cutting

- [x] T036 [P] `docs/en/web.md`, `docs/ru/web.md` (a page "Web interface": start, safety, the network mode,
  the service), links from `index.md`, `docs/{en,ru}/changes.md`, `llms.txt`, `llms.ru.txt`, the skill
  (`skills/viberdb/SKILL.md`: an agent starts `web` only when the owner asks), `AGENTS.md` (the layer in
  detail)
- [ ] T037 Size check: the release binary grows by at most 1 MB (SC-008); note the size in this task
- [ ] T038 Live checks of quickstart.md (macOS done 2026-12-27 on the Mac mini, macOS arm64, Viber of account
  ...851, schema 85, the build of the branch of #254: `install` made `~/Applications/viberdb.app` with its icon
  (`sips`: 512x512) and a valid `Info.plist`; `open` on it started `viberdb web --idle 10` and Safari; through
  the keyed link: chats with previews 0.12 s, the last 100 messages of the largest chat 0.07 s, a search 0.1 s,
  an export ZIP of 24 entries read whole; Ctrl+C ended the server with 0; uninstall took the application away.
  Windows done on the VM (T046). SC-001/SC-002 on the work copy (release, 399 chats, about 183 000 messages):
  the chat list with previews 0.61 s, the last 100 messages of a chat of 40 848 messages 0.34 s, a search 0.44 s
  through the page against 0.42 s by the command. Linux live updates on the laptop left): the laptop (Linux, profile, live updates in the test chat), the VM
  (Windows, profile), the work machine (`--backup`, the service state, `backup --follow --web` for a day), the
  Mac mini (macOS, a copy of ...851); the times of SC-001 and SC-002 noted here, counts only
- [x] T065 [US6] "Cancel the export" (`/api/export/<id>/stop`); [US1] the address opened by `hashchange` (FR-023), the
  paging past more than 1000 reactions in a row, the reactions of a page drawn once per message
- [x] T066 [US4] Over a backup copy the messages shown are read again when the copy changes (`refreshShown`): edits,
  marks of deletions and reactions in place
- [x] T067 [US11] `examples/screenshots.mjs`: every picture of the web interface in the documentation by one command
  (FR-031), from a backup copy of the made-up profile of `examples/demo-screenshot.rs`, which has avatars, a photo, a
  message deleted in Viber and an earlier avatar now; a picture of the address book
- [x] T068 [US8] The lasting session of the service, the page for a browser without one, a wrong key with a session (FR-034)

## Dependencies

- Phase 1 -> Phase 2 -> every story. US1 before US2 (search opens a chat through `messages.js`), US4 and US5
  after US1 (they change the pages of US1), US6 after US1, US7 and US8 after Phase 2 only (server options).
- T001 (the amendment) goes in the first PR, before any code that serves.

## Parallel opportunities

- T003 beside T004-T008; T011 beside T013 and T014; T026 beside T023-T025; T036 at any time after T009.

## Implementation strategy

- MVP = Phases 1-4 (core and safety, reading, search), one PR with a commit per phase if CI runners are slow.
- Then US4 + US5 (one PR), US6 (one PR), US7 + US8 (one PR), Phase 10 with the live checks before the
  release that ships `web`.
