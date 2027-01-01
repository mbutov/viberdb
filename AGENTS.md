# AGENTS.md

## What this is

`viberdb` gives read-only access to the history of Viber Desktop for Linux,
macOS (Apple Silicon) and Windows: chats, messages, contacts, attachments.
Use it instead of opening `viber.db` directly: the file is encrypted with
SQLite SEE, and viberdb decrypts it with its own code (no Viber needed).

## Running

* `viberdb <command>` when installed, `./viberdb <command>` for a downloaded
  release binary, or `cargo run --release -- <command>` from a checkout.
  `install` copies the binary into `~/.local/bin`, `upgrade` replaces it with
  the newest release, `uninstall` removes it and `~/.cache/viberdb`.
* Profile: `~/.ViberPC` (Linux), `~/Library/Application Support/ViberPC`
  (macOS), `%APPDATA%\ViberPC` (Windows). Cache: `~/.cache/viberdb`, on macOS
  `~/Library/Caches/viberdb`, on Windows `%LOCALAPPDATA%\viberdb`.
* viberdb needs only the profile: not Viber, its libraries or the network.
  Each command finds the key, then brings the decrypted copy of the account
  in the cache, `~/.cache/viberdb/<phone>.db`, to the state of `viber.db` and
  its WAL page by page (only changed pages are decrypted and written; nothing
  when nothing changed), then reads the copy. `--refresh` builds it anew.
  When Viber keeps changing the database during five reads, another viberdb
  keeps reading the copy for over 5 s, or (Windows) a rebuilt copy cannot
  replace the open one, the previous copy answers with "<why>; the data may
  lag behind (cache of <time>)" on stderr.
* Prefer `--format json` (JSON Lines) or `--format tsv` when parsing output.
  Text output is for people; multi-line messages are indented.
* Diagnostics go to stderr, data to stdout; exit code 1 on errors.

## Commands

* `info` - profile path, accounts, which key scheme opened the database, the
  cache and its sync (`sync`: fresh, current, stale; `sync_report`), schema
  and Viber version, counts, time of the last event.
  Start here when something fails.
* `chats [--grep T] [--kind group|direct|community] [--limit N]` - ids, names,
  message counts, last activity; `--grep` also finds groups by members.
* `contacts [--grep T]` - contact ids, phones, names; `--grep` also the name in
  Viber. Names ignore case, "ё"/"е" and the isolation marks; a phone matches in
  any form by its last 9 digits; rows get `match`. Also `client_name`,
  `birthday`, `in_address_book`; `--chat`, `--with-messages`; `-o FILE` (spec
  006, `cmd/contacts_file.rs`): vCard 3.0 or CSV, private, never in the profile.
  any form by its last 9 digits; rows get `match`.
* `members CHAT [--all] [--role] [--sort] [--history]` - the members of a chat
  (spec 008, `cmd/members.rs`): roles by `PGRole` (`members::role_name`), counts
  of `messages`, the left ones of a backup copy (`ViberdbMembers`); `--history`
  from the service messages 66, 67, 69, 77 (`Body` is the MID). `chats --member`.
* `messages CHAT [--since T] [--until T] [--last N] [--reactions] [--files]
  [--deleted]` - one chat in time order; `--files` adds `local_path` of
  attachments; `--deleted` only messages deleted in Viber (type `deleted`, or
  marked in a backup copy).
* `search [TEXT] [--chat CHAT] [--kind group|direct|community] [--from CONTACT|me]
  [--type T[,T]] [--deleted] [--since T] [--until T] [--limit N] [--meta]` -
  case-insensitive substring search ("ё" = "е"), newest first, in the message
  text, file names, link previews (text, title, URL), shared contacts (name,
  phone), pins and invitations; not in the quoted text of replies. Without
  TEXT a filter is needed. `--meta` searches the whole JSON metadata (keys and
  technical values too). Records add `hit`, `block`, `match` (where it
  matched); more matches than `--limit` are counted on stderr. `--word`,
  `--regex` (the `regex` crate: linear time), `--forms` (Snowball stems,
  `rust-stemmers`), `--fuzzy` (Levenshtein) read TEXT otherwise. `--context N`
  (`--context-before`, `--context-after`) adds the messages around each match
  in blocks; `--oldest`; `--summary [--by chat]` gives a row per chat
  (`messages`, `first`, `last`) instead of messages.
* `stats [--by DIM[,DIM]] [--chat] [--kind] [--from] [--type] [--deleted]
  [--since] [--until] [--sort] [--limit]` - counts of the messages of `messages`
  (spec 007, `cmd/stats.rs`): one pass, rows keyed by the dimensions, zeros for
  hours, days and periods; no text.
* `calls [--with CONTACT] [--chat] [--since] [--until] [--direction]
  [--outcome] [--missed] [--deleted] [--summary --by with|chat|month|year]` -
  the call log (spec 009, `cmd/calls.rs`): every call read once with its
  other party and `called_back`; `call_outcome` by `history::record::Call`
  (status 9, 6, else the duration); `call_media` stays null.
* `links [CHAT] [--from] [--since] [--until] [--domain] [--deleted] [--summary
  --by domain|chat|from|month]` - addresses of link messages (`Message::link`,
  `Info.URL`, `Title`) and of `http(s)://` in texts (spec 010, `cmd/links.rs`); no
  network.
* `attachments [CHAT] [--type] [--from] [--found|--missing] [--deleted]
  [--orphans] [--copy-to DIR] [--summary --by type|chat|from|month]` - where the
  files of a chat (or of every chat) are on disk (spec 010, `cmd/attachments.rs`;
  `cmd/attachments/`: `records.rs`, `summary.rs`, `copy.rs`); `no_profile` with
  `--plain`; copies as `DIR/[<chat>/]YYYY-MM/<time>_<sender>.<ext>`.
* `export CHAT... -o DIR [--since] [--until] [--deleted] [--force]` - chats
  into DIR (spec 003): `index.html`, per chat `<id>/` with pages by month,
  `messages.jsonl`, `export.json`, `files/`; private, written through
  `*.part`; a repeated run updates it; not inside the profile; not an MCP tool.
* `sql QUERY` - one reading SQL statement on the decrypted copy: SELECT and
  reading pragmas; writes, ATTACH, VACUUM (INTO), setting pragmas and
  extensions are refused (exit code 1), see `read_only_sql` in `src/cmd/sql.rs`.
* `watch [--chat CHAT]... [--reactions] [--since CURSOR|AGE|TIME]
  [--interval S]` - follow a running Viber, one event record per line
  (`event`: message, edited, reaction, deleted; `cursor`) until stopped;
  `events --after CURSOR [--limit N] [--wait S]` - one batch after a cursor,
  deletions included, the last line is the new cursor (`--wait` up to 120 s
  for the first event). A cursor is `EVENT.REACTION.DELETION`. Run them only
  when the user asked to follow Viber, and stop `watch` when the task is over.
* `decrypt [-o FILE] [--force]` - sync the copy in the cache and print its
  path, or write it into FILE, a plain SQLite file for other tools (never
  inside the Viber profile; an existing file is replaced only when it
  is an SQLite database, or with `--force`); later
  `--plain FILE` reads such a copy without a profile (`--account PHONE`
  names the owner, default contact 1).
* `backup DIR [--no-files] [--force]` - one backup copy in DIR (it must
  exist; never inside the profile; a non-empty foreign DIR needs `--force`),
  for cron: the history of every account as a plain SQLite file
  `DIR/<phone>/history-<N>.db`, files of messages, thumbnails, avatars, the
  manifest `DIR/viberdb-backup.json`; messages deleted in Viber stay, marked.
  `--add SOURCE` (spec 004) merges another backup copy, a profile copy (its
  caches in `<cache>/sources/<md5 of the path>`) or a plain file (`--account`):
  `history::add_source`, the merge in mode `Source` (no deletion marks, origin 0).
  A record per account on stdout. `backup --check [--repair] DIR` checks the
  copy against the manifest (paths of problems on stderr). The global
  `--backup DIR` reads the copy (`info`, `chats`, `contacts`, `messages`,
  `search`, `attachments`, `sql`; `decrypt`, `watch`, `events` refuse it).
  Run `backup` only when the user asked for a backup.
* `diff OLD [NEW]` - differences of two sources (spec 012, `cmd/diff.rs`): by
  token, content = text, type, file name, size, MD5; deletions only within the
  period of the new side (not a community cleanup, not what only sources brought).
* `forget DIR [--chat] [--since] [--until] [--message TOKEN] [--deleted-by-me]
  [--dry-run]` - chosen messages leave the backup copy (current and older
  histories rewritten with `secure_delete` and VACUUM, their files) and the
  deletion journal of the cache (spec 020, `backup/forget.rs`); only on the
  user's request. `[backup] keep_own_deletions` / `forget_own_deletions_in`
  let the owner's deletions leave the copy at each run (`history::Forget`).
  `[backup] kinds` / `include` / `exclude` (or `--kinds`, `--include`,
  `--exclude`) are the chat filter of the copy (spec 021, `backup/filter.rs`):
  the messages of skipped chats are taken out of the page copy before the
  merge (`history::strip`), so they are never marked deleted; `--dry-run`.
  `forget` also takes `--kind`, `--excluded`, `--from-sources`, `--origin`
  (`ViberdbOrigin.Source`, recorded by `--add`) and `--files-only`
  (`dropped_files` in the manifest); emptied chats leave whole
  (`history::remove_chats`).
* `restore -o FILE --backup DIR` - a database for Viber (spec 023, `cmd/restore.rs`,
  `backup/history/restore/`, SQL in `viber/restore.rs`): the database of the
  profile in memory with its triggers, plus what only the copy has, with ids
  above Viber's counters; `guard.rs` proves the rows of the profile did not
  change, `pairs.rs` finds and joins split chats. Never writes into a profile.
* `docs [schema] [--full] [--section TITLE] [--lang en|ru]` - `llms.txt` (or the
  pages of the database, `docs/en/{schema,codes,queries,versions}.md`; or
  `llms-full.txt`, or one section of it) from the binary; `--lang ru` - the same in
  Russian (`llms.ru.txt`, `docs/ru`).
* `mcp` - an MCP server on stdin and stdout (spec 011): the reading commands
  (`info`, `chats`, `contacts`, `messages`, `search`, `attachments` without
  `--copy-to`, `sql`, `events`, `docs`) are its tools, with the same
  parameters (as `snake_case`) and records (`token`, `reply_to`, `edit_of` as
  strings); the global options are given at its start only, a tool may pick
  another `account`; `page` and `offset` page the records, `next` says how to
  go on (`events`: by its cursor). The owner connects it to an agent; an
  agent does not start it for itself.
* `install [--dir DIR]`, `upgrade [--version TAG] [--force]`,
  `uninstall [--dir DIR] [--keep-cache]` - the binary itself; do not run
  `uninstall` without being asked: it deletes the cache with the decrypted
  copies.

`CHAT` is an id (from `chats`), an exact name, a unique part of a name, or the
phone number of the other person in a direct chat.
Ambiguous names fail with the list of candidates; then use the id.

## Message records

JSON fields: `time` (local), `ts` (epoch ms), `chat_id`, `chat`, `outgoing`,
`sender` (`me` for own messages), `sender_phone` (null for a person outside
the owner's address book, an empty `Contact.Name`, unless the global
`--phones`; `contacts` and `chats` hide the same phones), `sender_id` (the
ContactID of the author, the owner's `self_id` for own messages), `type`, `text`, `token`,
`reply_to`, `reply_text`, `file_name`, `file_size`, `file_md5`,
`payload_path`, `thumbnail_path`, `edited`, `forwarded` (a mark of a forward:
`Info.generalFwdInfo`, bit 23 of the message flag, client flag 4 of an own
message; null for `deleted`), and `local_path` with `--files`;
from a backup copy also `deleted_in_viber` and `deleted_for` (`everyone`,
`me`) on messages deleted in Viber.
An edit is an event of its own (`Info.edit.token` names the original, which
already has the new text): it is left out when the original is in the history.
A `deleted` event has only `time`/`ts` (when the deletion was noticed),
`chat_id`, `chat`, `token` and `deleted_for` (`everyone`, `me`).

`type`: text, photo, video, sticker, location, voice, formatted, link,
contact (text is name and phone), file, pin, deleted (72, for everyone), service
(66, 67, 69, 77: members of a group added, removed, left), call, reaction
(with `--reactions`; text names the token of the liked message),
`typeN` for unknown codes, or `unknown` when the message has no type.
Table layout: `docs/en/schema.md`; codes: `docs/en/codes.md`; query samples:
`docs/en/queries.md`; Viber versions,
old schemas and their transitions: `docs/en/versions.md`.

## Attachments

A file is found by the stored `PayloadPath`, then by its name in the
downloads folders, then by `file_md5` among the downloads, then the
thumbnail.
Status `missing` means Viber never downloaded it on this machine: opening the
message in Viber downloads it.
Files of a copied profile are looked up in `<copy>/ViberDownloads` and
`<copy>/<phone>/Thumbnails` (or `--downloads DIR`).

## Rules

* Never write to the original profile: `viber.db`, its WAL and `config.db`
  are read as bytes (`store/live.rs`, `store/profile_file.rs`), never opened with
  SQLite, never locked; nothing is created next to them. Keep it that way.
* The key is never printed or stored (`store::see::Key` shows only its algorithm).
* The history is private: do not print whole chats into shared places, do not
  commit decrypted copies (`*.db` is ignored by git).
* The tool cannot send messages and must not try.
* A bug found while using or changing viberdb goes to GitHub issues
  (`gh issue create`; with the user's consent when they did not ask for it):
  the version, the OS, the Viber version and schema, the command and the
  error, never the text of messages, names or phone numbers from the history.

## Code

Rust, one crate, `src/` in layers (directories, spec
`specs/015-code-structure`). Each layer may use only the layers listed
(`tests/architecture.rs` checks it):
base (error, paths, platform, interrupt, json and SQLite helpers) - nothing;
viber (schemas 69/83/85/86, table and column names, codes, SQL, migration) - base;
store (profile, keys, SEE, WAL, live files, cache, deletion journal) - viber,
base; history (typed records, CHAT, queries, following, files by given
folders) - viber, base; backup (the backup copy) - history, store, viber,
base; export (the chat export, spec 003) - history, base; out (Record, Sink,
text/tsv/json) - base; setup (install, upgrade, net, bundled docs) - base;
cmd (one file per command) - backup, export, history, store, out, setup,
viber, base; mcp (the MCP server) - cmd, out, setup, base; web (the web
interface) - mcp, cmd, out, setup, base; cli - web, mcp, cmd, out, setup,
base; main.rs - cli.

* A command is `cmd/<name>.rs`: `Params` (clap `Args`) and
  `run(ctx, &Params, sink)`. It never prints, never exits and has no SQL of
  Viber; records and notes go to the `Sink`. The CLI (and the MCP server of
  spec 011) call the same `Command::run`; which sources a command takes is
  `Command::accepts`, nowhere else.
* Viber's table and column names, codes and schema differences live only in
  `src/viber/`, without exceptions; other code queries the normalized
  subqueries of `viber::sql` (the backup copy: `viber::merge` and
  `viber::readme`). A new schema starts in `src/viber/schema.rs`, with its
  synthetic history in `tests/support/history.rs` and golden outputs.
* The fields of a record are written once, in its `json()`; its text in one
  place (`text()` or `cmd/render.rs`). A changed or new field changes
  `docs/{en,ru}`, `llms.txt` and `changes.md`.
* The cache is synced before a connection to it is opened: `Ctx::ready` gives
  a path, `Ctx::open` opens it; drop the history before the next sync (`watch`,
  `events --wait`, the MCP server).
* Size: a function up to 60 lines and 5 arguments, cognitive complexity up to
  15 (`clippy.toml`), a file up to about 500 lines of code; split instead of
  `#[allow]`. Every `#[allow]`/`#[expect]` has a `reason`.
* Output changes show up in `tests/golden/`: `VIBERDB_BLESS=1 cargo test --test
  golden` rewrites the files; review their diff in the PR.

Layers in detail:

* `main.rs` - only `cli::main()`.
* `cli/` - argv (clap), the global options (`source.rs`: where the data is,
  turned into `cmd::SourceSpec`), stdout and stderr, exit codes, broken
  pipe; with `mcp` the only layers that print.
* `mcp/` - `viberdb mcp` (spec 011), an entry beside `cli`: `protocol.rs`
  (JSON-RPC lines; MCP 2026-07-28: the version in `_meta` of each
  request, `server/discover` with the rules; the earlier revisions after
  `initialize`, `Era::shape` of their results; the notice),
  `tools.rs` (the tools and their input schemas from the clap `Params` of the
  commands; a tool has only the parameters `PARAMS` lists for it, which also
  lists the writing options it leaves out, and a test fails on an option in
  neither list; the arguments of a call -> argv -> the same `Params`), `sink.rs`
  (the sink of a call: a page of records, notes, the cursor; a full page
  stops the command with `Error::Stopped`), `mod.rs` (the loop over stdin,
  each call in a thread, `notifications/cancelled`, the end with stdin).
  Which commands are tools is `cmd::accepts(name).mcp`. `mcp::run_tool` runs
  one tool call; the web interface calls it too.
* `web/` - `viberdb web` (spec 022), an entry beside `cli` and `mcp`:
  `http.rs` (one HTTP/1.1 request per connection, with limits; responses
  with a length or chunked), `guard.rs` (the secret of the run, the session
  cookie derived from it (the service's one lasts 400 days), the checks of `Host`, `Origin`, `Sec-Fetch-Site`,
  the headers of every response; `/proof` and `/code` for other viberdb
  processes), `code.rs` (HMAC-SHA256, the one-time codes the browser is
  opened with, the nonces of `/code`), `routes.rs` (every request passes the
  guard; the pages of `src/web/assets/` and the icons of the site are carried files of `setup::files`, listed by build.rs), `api.rs`
  (`POST /api/call/<tool>`: `mcp::run_tool`, so the pages get the records
  of the commands and only what reads; `/api/state`: `info` of the source and of
  the copy of the config, and the wait for the copy to change), `files.rs`
  (`/file`, `/avatar` through `cmd::web_files`), the network mode in `guard.rs`
  and `routes.rs` (`--listen` with a password: an IP address or a name of
  this computer on the port, the login page `assets/login.html`, the growing
  wait after wrong passwords from any address; otherwise `assets/enter.html`
  says how to get in), `export.rs`, `zip.rs` and `progress.rs` (`POST
  /api/export`: `cmd::export::plan` writes what the export generates into a
  temporary directory of the cache and lists the files of messages where they
  are; both streamed as a stored ZIP with ZIP64 when needed, the directory
  removed after the download; `GET /api/export/<id>`: how far it is, for the
  page), `contacts.rs` (`/contacts.vcf`, `/contacts.csv`: the file of
  `contacts -o`), `about.rs` (version, site,
  the newer release, `POST /api/upgrade`), `instance.rs` (one server per
  source: its record in `<cache>/web/`, checked by `/proof`, a one-time link
  from it by `/code`), `kept.rs` and `service.rs` (the
  server the backup service runs: `cli` starts it in a thread of `backup
  --follow` with `[backup] web`, the secret kept next to config.toml and read
  again when it changed; an upgrade from the page asks the process to stop
  and `cli` exits with 75 so the service manager starts the new binary).
  `tray.rs` (Windows only: the icon of the service's server in the tray, a
  hidden window and its message loop in a thread; `cli` takes it away at the
  end). Loopback and a port the system gives
  by default; a thread per connection, at most 32; Ctrl+C stops it
  (`interrupt::gentle_stop`). The pages put the history into the DOM only as
  text (no `innerHTML`), under a CSP of `'self'`.
* `cmd/` - one file per command: `Params` (clap `Args`) and
  `run(ctx, &params, sink)`; a command never prints or exits, its records
  and notes go to the `Sink` (`out/sink.rs`). `Command::accepts` is the one
  table of which sources (`--plain`, `--backup`) a command takes.
  `ctx.rs` - `Ctx`: the source (live profile, `--plain`, `--backup`);
  `Ctx::ready` syncs the cache and gives only a path, `Ctx::open` then opens
  the history (`Opened`: the history and its `Origin`, which tells where the
  files of messages are);
  `render.rs` - the text of messages and events; `follow.rs` - event
  records of `watch` and `events` (below); `backup_follow.rs` - the loop of
  `backup DIR --follow` (spec 018): a look at the live files every 2 s, an
  update (the run of `backup DIR`) at most once per `--every`, a gentle stop
  (`base/interrupt.rs`: the first signal only asks, the pending change is
  written).
  `install.rs` with `--service backup DIR` writes `[backup]` of config.toml
  (`base/config.rs`: `set_table`) and registers `setup/service.rs` (the
  definitions of the three platforms, made anywhere, so tests check all).
* `base/` - uses no other layer:
  * `error.rs` - `Error`, `Result`, `fail`; `paths.rs` - `~`,
    absolute paths, private files and directories.
  * `platform.rs` - what differs between the platforms: home, profile and
    cache locations, the machine id (`/etc/machine-id`, `IOPlatformUUID`,
    `MachineGuid` without dashes), release file names (`linux-x86_64`,
    `macos-arm64`, `windows-x86_64`), host name, free space, a closed stdout.
    Unix-only code (file modes, the passwd owner) is under `cfg(unix)`; on
    Windows the files of the user are private by their ACL.
  * `interrupt.rs` - Ctrl+C removes a half-written file (`decrypt -o`).
  * `config.rs` - `config.toml` (spec 017): its path, the part of TOML the
    settings need; keys it does not know are left alone.
  * `json.rs` - values as text (`plain`, `truthy`), names without bidi
    marks; `hash.rs` - hex, md5 and sha256 of files; `sqlite.rs` - read-only
    connections, column values as JSON and text, one read transaction.
* `viber/` - what viberdb knows of the database of Viber: `schema.rs` (the
  schemas 69, 83, 85, 86, `Layout::detect`: the tables of 27.x or 29.x and the
  optional parts, the schema and Viber version), `codes.rs` (message codes,
  event types, flags), `sql.rs` (the normalized subquery of messages and
  reactions with the same columns for every schema, the other queries over
  Viber's tables), `migrate.rs` (our own translation of a history from schema
  69 to 83, no SQL of Viber in the repository), `merge.rs` (what the merge of
  a backup history reads and which tables it carries over), `readme.rs` (the
  lines of README.txt of a backup copy that name Viber's tables). Other code
  does not name Viber's tables.
* `store/` - where the bytes come from and where copies go:
  * `profile.rs` - profile directory, accounts in `config.db` (unencrypted,
    read by `profile_file.rs`: the bytes with the committed WAL applied,
    opened by SQLite in memory), machine-id, owner, downloads folders.
  * `keys.rs` - key candidates, see `docs/en/keys.md` (self-contained: the
    tests include it by its path).
  * The decryption (spec `specs/001-native-decryption`, the format in
    `docs/en/keys.md`):
    * `see.rs` - the SEE page format: the AES key from the key bytes
      (`aes128:`/`aes256:` prefix, repeated to the length), AES-OFB with
      IV = page number LE32 + the 12-byte nonce at the start of the reserve
      (a reserve under 12: its bytes padded with zeros); bytes 16-23 of page 1
      stay open; a key fits when page 1 starts with `SQLite format 3`;
      `Key::plain()` is the "key" of an open database (scheme `plain`).
    * `wal.rs` - the WAL as SQLite recovers it: salt, checksums over the
      encrypted frames (both byte orders), frames up to the last commit.
    * `live.rs` - `viber.db` and its WAL read as bytes (`io.rs`: positioned
      reads); a read is repeated (up to 5 times) when the size or mtime of
      either file changed meanwhile.
    * `cache/` - `<cache>/<phone>.db`: a plain SQLite file with the page
      size and reserve of the source; each page keeps the reserve (nonce) of
      the source page it came from, so a sync rewrites only pages whose nonce
      differs (a database without nonces - open, or a reserve under 12 - has
      the XXH64 of its live pages in `<phone>.db.pages`, `versions.rs`, and a
      change between open and encrypted or of the reserve builds anew) (in place, under `BEGIN EXCLUSIVE` of another connection, so
      readers wait) and grows or cuts the file; the header says rollback
      journal (bytes 18-19 = 1) and gets a new change counter. Metadata in
      `<phone>.db.json` (written only when the cache changed; `syncing` while
      pages are written: an interrupted sync makes the next one build anew),
      one sync per account under `<phone>.lock`. Before writing, a sync takes
      the rows of the pages it replaces, cuts or frees and compares them
      afterwards (`deletions.rs`); deletions and changed call records go into
      the journal `<phone>.deleted.db` (`journal.rs`: SQLite, no text, 30 days
      and 100 000 records); a rebuild compares the old and the new cache or
      writes a `gap`. Files: `mod.rs` (`Cache`, `sync`, the lock of the
      account), `meta.rs` (`Meta`), `report.rs` (`SyncReport`), `update.rs`
      (a sync page by page), `rebuild.rs` (a build from scratch), `pages.rs`
      (pages and the header), `copy.rs` (`decrypt -o`, the fingerprint).
    * `decrypt.rs` - the key search, `decrypt()` for the commands (sync, then
      the command opens the copy; closing a descriptor drops the POSIX locks
      of the process, so the raw reads and writes of the cache go through
      `cache::kept`, one descriptor per cache file kept open for the life of
      the process: the web server syncs in one thread while others read),
      `Session` (the key found once, for `watch` and `events
      --wait`), the checks of `decrypt -o`.
* `history/` - reading a decrypted copy, whatever its schema: `mod.rs`
  (`Data::open`), `contacts.rs` (`Contact`, `Grep`: `--grep` and what it
  matched), `fold.rs` (how names and text compare: case, "ё", isolation marks),
  `phone.rs` (phones in any form, by the last 9 digits), `chats.rs` (names,
  kinds, members, CHAT by id, name or phone), `record.rs` (the records: `Message`, `Deleted`, `Event`, each with
  its `json()`; fields stored by Viber stay JSON values), `message.rs` (the
  query and its filters: chats, time, author, types, deleted; a row as a
  `Message`), `search.rs` (`Matcher`: what a search looks for, in which field
  of a message it matched), `stem.rs` (words, Snowball stems, Levenshtein),
  `context.rs` (the blocks of messages around matches),
  `files.rs` (`Attachments`: files of
  messages by given folders or by the files of a copy), `follow.rs` (`Cursor`:
  last EventID, 29.x last ReactionID, position in the deletion journal - all
  AUTOINCREMENT; what came after it; event records), `time.rs`.
* `export/` - the chat export (spec `specs/003-chat-export`): `dir.rs` (where
  it may be written, the marker `viberdb-export.json`, private files written
  through `*.part`), `files.rs` (copy names of time and token; `Store`:
  the files copied, or only listed for the archive of the web interface),
  `html.rs` (escaping, the page frame with its Content-Security-Policy,
  the style), `pages.rs` (table of contents, chat page, month pages).
* `backup/` - the backup copy (spec `specs/002-backup`, research.md there),
  a layer above `store` and `history`: it syncs the caches, reads the history
  and its files and writes the copy; its functions return records and
  stderr lines, `cmd/backup.rs` gives them to the sink:
  * `mod.rs` - `backup DIR`: checks of DIR, its lock, the caches of all
    accounts first, the plans, the free space, then what each plan writes,
    the manifest (the commit) and the removal of the previous generation.
  * `plan.rs` - the plan of an account (`Plan`): a history whose profile
    changed by the fingerprint of the cache pages (or its content), files
    not yet in the copy, the deletions of the owner; the free space.
  * `in_place.rs` - the current history updated in one transaction, only
    the changed rows (research R12), its mark and what follows an
    interruption; else `generation.rs` writes a new file.
  * `generation.rs` - what a plan writes: the files, the next history
    generation (the previous one kept aside on a schema change, an
    unknown schema kept aside), the removal of earlier generations, the
    record of the account.
  * `report.rs` - the copy read: `open` and `info` for `--backup`,
    `--dry-run`, the records as text.
  * `files.rs` - files and thumbnails of messages, avatars.
  * `check.rs` - `--check`, `--repair`.
  * `manifest.rs` - `viberdb-backup.json`; `readme.rs` - `README.txt`.
  * `history/` - a history: a page copy of the cache, Viber's triggers
    dropped, the rows of the previous history the profile lost carried over
    (contacts and chats matched by MID, phone, token, the other person;
    taken ids become negative), the tables `ViberdbDeleted`,
    `ViberdbOrigin`, `ViberdbMembers`. Files: `mod.rs` (`build`, the
    meeting of two schemas), `sides.rs` (contacts and chats matched, the
    journal of members), `merge.rs` (the fate of each message, its mark and
    reactions), `carry.rs` (the rows written, by the tables of
    `viber::merge`), `in_place.rs` (the rows that differ written into the
    current history).
* `cmd/follow.rs` - `watch` and `events`: event records from the cache and the
  deletion journal (`store/journal.rs`) merged by time (`history/follow.rs`); cursor checks (ahead, older than the
  journal, gaps). A watcher keeps nothing of the history: it looks at the
  size and mtime of viber.db and its WAL every `--interval` seconds, syncs
  the cache only after a change, opens the cache and the journal, reads and
  closes them; several watchers share one sync. How Viber records edits and
  deletions:
  `docs/en/schema.md`.
* `out/` - `Record` (`json()` and `text()` of a record), `Sink` (where a
  command puts records and notes) and `Out`, the sink of the CLI: JSON Lines,
  TSV quoted like a CSV writer, text.
* `setup/` - `install`, `upgrade`, `uninstall`; `net.rs` - HTTPS;
  `update.rs` - the background check for a new release (spec 017): the mark
  `<cache>/update.json`, when a check is due, the line for stderr; the CLI
  starts `viberdb __check-update` detached; `.cargo/config.toml` sets
  `VIBERDB_NO_UPDATE_CHECK=1` for the processes cargo runs, so tests make no
  requests;
  `files.rs` (with `build.rs` and `build-support/archive.rs`) - the files the
  binary carries (`llms.txt`, `llms.ru.txt`, the skill, `docs/en/*.md`,
  `docs/ru/*.md`, the icons of the site, `mcpb/icon.png`, `src/web/assets/*`),
  a text (`text`) or bytes (`bytes`) by its path: the only way to them; one deflate archive in the binary, unpacked on
  the first use and kept for the process (a new carried file: a path in
  build.rs, or a file in one of its directories);
  `bundle.rs` - the documentation in English and Russian made of them
  (`llms.txt`, `llms-full.txt`, the pages of the database for `docs schema`);
  `install` writes it into the data directory (`~/.local/share/viberdb`, Windows the
  installation directory) and removes the viberdb-unsee of earlier versions,
  `uninstall` removes it.

Releases:

* `.github/workflows/release.yml` - one tag `X.Y.Z` without a prefix (the
  version in `Cargo.toml`) releases everything: viberdb per platform (Linux
  static musl, macOS on `macos-latest`, Windows with the C runtime inside);
  the release has `viberdb-*`, `SHA256SUMS` and attestations. On a pull
  request that changes the platform code or the workflow it only builds Linux
  and Windows (the files stay as artifacts).
* macOS is tested only by hand and in a release (the owner's decision of
  2026-12-28: the hosted macOS runners were often not given and the job was
  cancelled): `gh workflow run macos.yml --ref BRANCH` (lints and tests),
  `gh workflow run release.yml --ref BRANCH` (the binaries), or the CI set on
  the test Mac mini.
  `viberdb upgrade` finds the newest version tag (the first Rust release was
  still tagged `v0.3.0`). There are no `helper-N` releases any more
  (`helper-4` was the last).
  The job `npm` then publishes `@viberdb/<os>-<cpu>` (made by
  `npm/platform.mjs` from the release binaries) and the launcher
  `npm/viberdb` by trusted publishing (OIDC, no token; the connections on
  npmjs.com name `release.yml`). A new version is set in `Cargo.toml` and in
  `npm/viberdb/package.json` (its `version` and `optionalDependencies`);
  `tests/release.rs` fails when they differ. `npm/check.mjs` installs the
  packed packages and runs `npx viberdb --version` in CI on every platform.
  The launcher sets `VIBERDB_NPM=1`: `setup::from_npm` makes `upgrade`
  defer to npm.
  The release also packs `mcpb/` with the three binaries into
  `viberdb.mcpb` (a job without rights), and the job `mcp` publishes `server.json` into the MCP
  Registry (`mcp-publisher login github-oidc`; `mcpName` in the npm package
  proves the name). The version is also in `skills/viberdb/SKILL.md`,
  `server.json` (twice), `.claude-plugin/plugin.json`,
  `gemini-extension.json`, `mcpb/manifest.json`: `tests/release.rs` checks
  them all.
* `setup/shortcut.rs` - the shortcut `install` puts (spec 022 FR-025): a
  `.desktop` file (Linux), `~/Applications/viberdb.app` (macOS), a Start menu
  link made through PowerShell and WScript.Shell (Windows); it runs `viberdb
  web --idle 10`; `uninstall` removes it. `setup/browser.rs` opens a link.
* `setup/user_path.rs` - the user PATH of Windows (`HKCU\Environment`, value `Path`, never the
  system one): `install` appends its default directory when it is not in PATH (entries compared
  ignoring case, `%VARS%` expanded, without trailing backslashes; the others and the value type kept),
  `uninstall` removes the entries that are that directory, then `WM_SETTINGCHANGE` is broadcast. A
  directory of `--dir` (and so `upgrade` of a binary run from elsewhere) is not added. The text editing is
  plain code tested everywhere; the registry is behind `cfg(windows)`.
* `setup/agents.rs` - the skill (carried in the binary) in
  `~/.claude/skills` and `~/.agents/skills`, the MCP server in the agents of
  the user (`install --skill`, `--mcp AGENT`, `uninstall`); only what
  viberdb wrote is removed (the front matter of the skill, the key
  `viberdb`).
* The icon of `viberdb.exe`: `assets/viberdb.ico` (PNG images 16-256 made
  from `docs/en/assets/icon.svg`); `build-support/winres.rs` turns it into a
  `.res` that build.rs gives the MSVC linker; `tests/icon.rs` checks it.
  Linux and macOS binaries have no icon of their own.
* `.github/workflows/test.yml` - fmt, clippy, tests on every push and PR;
  the oldest Rust (`rust-version`) builds too.
* Actions are pinned to commit SHAs with the version in a comment;
  `.github/dependabot.yml` updates them and the crates monthly.

Tests: synthetic databases only. `tests/support/sample.rs` makes them: a
plain SQLite database with 12 reserved bytes, encrypted page by page in the
SEE format, and WAL journals of real SQLite transactions with encrypted
frames; the unit tests include it from `src/main.rs`, `tests/cli.rs` builds a
whole profile with it (the key from `src/store/keys.rs`).
`tests/support/history.rs` is one synthetic history in the tables of each
schema (69, 83, 85, 86); `tests/golden.rs` runs the reading commands on it in the
three formats and compares the outputs with `tests/golden/` (Unix, `TZ=UTC`).
A change of output shows up there: `VIBERDB_BLESS=1 cargo test --test golden`
writes the files anew; review their diff in the PR.
`tests/samples.rs` runs each query sample of `docs/en/queries.md` on the three
schemas (the history with `samples_sql`) and compares it with
`tests/golden/samples/` (the same file for every schema); the Russian page must
have the same SQL.

`tests/web_js.rs` tests the JS of the web interface: `node --test` on
`tests/web-js/*.test.mjs` (alone: `node --test tests/web-js/*.test.mjs`; no npm
packages; skipped where there is no node, except on GitHub). `page.mjs` opens a
tab with the modules of `src/web/assets/` as they are, a document of
`index.html` and a server that answers from a list of messages; `dom.mjs` is
the part of the DOM the pages use: a page that needs more of it adds it there.

The pictures of the web interface (`docs/<lang>/assets/web*.png`) are made by one
command, both languages, from made-up data that lives in the repository as code:
`cargo build --example demo-screenshot --bin viberdb && node examples/screenshots.mjs`
(an argument puts them into another directory to look at first). Make them anew when
a change shows in them. `examples/demo-screenshot.rs` has the people, chats and messages and
writes a whole Viber profile; `examples/demo/` has the avatars and the photo (`NAME.jpg`
is `magick -background none NAME.svg -quality 85 NAME.jpg`); no databases are committed.

Documentation for people is the site https://mbutov.github.io/viberdb/
(`docs/en/`, `docs/ru/`, `zensical.en.toml`, `zensical.ru.toml`,
`.github/workflows/site.yml`: the newest release at the root, master under
`/dev/`, Russian under `/ru/`). A change of the documentation alone goes to
the root without a release: run the workflow with `site_from_master`
(`gh workflow run site.yml -f site_from_master=true`); it moves the tag `site`
to master and refuses when `src/`, `build.rs` or `Cargo.*` changed since the
release. Change both languages in the same PR: the
pages and their headings must match (`tests/docs.rs`). The pages
`decrypt-viber-db.md`, `export-viber-chats.md` and `viber-mcp-server.md` answer
what people search for; they repeat the other pages in short, so they are not in
`llms-full.txt`. The list `Documentation` of the main page keeps the anchors of the
sections that were on it (`{ #backup-copy }`), so old links find the new pages. The sitemaps list every page by themselves; the workflow adds
the date its source last changed and, after publishing, sends the changed
pages of the root to IndexNow.
`llms.txt` (published at https://mbutov.github.io/viberdb/llms.txt) is the
short version of this file for agents outside the repository; keep both in
step (`tests/docs.rs` checks that they name every command). `llms.ru.txt`
(published at https://mbutov.github.io/viberdb/ru/llms.txt) is its Russian
version with the same headings; change both together. README and
README.ru are short and point to the site.
The development documentation (`specs/`, the constitution, this file, code
comments, commit messages and PRs) is in English only (owner decision
2026-12-23).
The skills of Spec Kit (`/speckit-*`) are not in git (owner decision
2026-12-24): catalogs of agents list every `SKILL.md` of a repository, and
the repository has one skill, `skills/viberdb`. `specify init` (or a copy)
puts them into `.claude/skills/` of a checkout; `.specify/` stays in git.

Checks: `cargo test` (`tests/smoke.rs` runs on the local profile and does
nothing where there is none; sessions that must not touch the real history
set `VIBERDB_NO_SMOKE=1` or run `cargo test -- --skip info_chats_messages`), `cargo clippy --all-targets -- -D warnings` and
`cargo fmt --check` clean.
Style: few common crates, small functions, no `unwrap` outside tests, English
comments and docs.
