# AGENTS.md

## What this is

`viberdb` gives read-only access to the history of Viber Desktop for Linux and
macOS (Apple Silicon): chats, messages, contacts, attachments.
Use it instead of opening `viber.db` directly: the file is encrypted with
SQLite SEE and only the driver shipped with Viber can open it.

## Running

* `viberdb <command>` when installed, `./viberdb <command>` for a downloaded
  release binary, or `cargo run --release -- <command>` from a checkout.
  `install` copies the binary into `~/.local/bin`, `upgrade` replaces it with
  the newest release, `uninstall` removes it and `~/.cache/viberdb`.
* Profile: `~/.ViberPC` (Linux), `~/Library/Application Support/ViberPC`
  (macOS). Cache: `~/.cache/viberdb`, on macOS `~/Library/Caches/viberdb`.
* Viber's SQLite driver is taken from `/opt/viber` or `/Applications/Viber.app`;
  on Linux without an installed Viber run `viberdb get-viber` once: it downloads the latest `.deb` and
  unpacks the driver and Qt into `~/.cache/viberdb/viber/<version>/`
  (`current` points to it, older versions are removed; `--force` downloads
  again; without network the existing copy is used).
  Do not download it when `/opt/viber` exists.
* First run downloads the released `viber_see` (sha256 in
  `native/prebuilt.json`) into `~/.cache/viberdb/bin/prebuilt/`, or builds
  `native/viber_see.cpp` when that is not possible (needs `g++` and Qt 6
  headers; on macOS clang and a Qt 6 SDK), and decrypts `viber.db` into
  `~/.cache/viberdb/<phone>.db`; later runs reuse the cache until `viber.db`
  or its WAL changes (`--refresh` forces a new copy).
* Prefer `--format json` (JSON Lines) or `--format tsv` when parsing output.
  Text output is for people; multi-line messages are indented.
* Diagnostics go to stderr, data to stdout; exit code 1 on errors.

## Commands

* `info` - profile path, accounts, which key scheme opened the database,
  counts, time of the last event.
  Start here when something fails.
* `chats [--grep T] [--kind group|direct] [--limit N]` - ids, names,
  message counts, last activity.
* `contacts [--grep T]` - contact ids, phones, names.
* `messages CHAT [--since T] [--until T] [--last N] [--reactions] [--files]`
  - one chat in time order; `--files` adds `local_path` of attachments.
* `search TEXT [--chat CHAT] [--since T] [--limit N] [--meta]` -
  case-insensitive substring search, newest first, in the message text, file
  names, link previews (text, title, URL), shared contacts (name, phone),
  pins and invitations; not in the quoted text of replies.
  `--meta` searches the whole JSON metadata (keys and technical values too).
* `attachments CHAT [--copy-to DIR] [--missing]` - where the files of a chat
  are on disk; copies them as `DIR/YYYY-MM/<time>_<sender>.<ext>`.
* `sql QUERY` - any read-only SQL on the decrypted copy.
* `decrypt [-o FILE]` - write a plain SQLite copy for other tools; later
  `--plain FILE` reads such a copy without a profile (`--account PHONE`
  names the owner, default contact 1).
* `build-helper` - build the native helper locally; a local build is used
  instead of the released one.
* `get-viber [--force]` - download the latest Viber `.deb` when Viber is not
  installed; prints the directory, the version and whether it downloaded.
* `install [--dir DIR]`, `upgrade [--version TAG] [--force]`,
  `uninstall [--dir DIR] [--keep-cache]` - the binary itself; do not run
  `uninstall` without being asked: it deletes the cache with decrypted
  copies and the downloaded Viber libraries.

`CHAT` is an id (from `chats`), an exact name, a unique part of a name, or the
phone number of the other person in a direct chat.
Ambiguous names fail with the list of candidates; then use the id.

## Message records

JSON fields: `time` (local), `ts` (epoch ms), `chat_id`, `chat`, `outgoing`,
`sender` (`me` for own messages), `sender_phone`, `type`, `text`, `token`,
`reply_to`, `reply_text`, `file_name`, `file_size`, `file_md5`,
`payload_path`, `thumbnail_path`, and `local_path` with `--files`.

`type`: text, photo, video, sticker, location, voice, formatted, link,
contact (text is name and phone), file, pin, deleted, service, call, reaction
(with `--reactions`; text names the token of the liked message),
`typeN` for unknown codes, or `unknown` when the message has no type.
Codes and table layout: `docs/schema.md`.

## Attachments

A file is found by the stored `PayloadPath`, then by its name in the
downloads folders, then by `file_md5` among the downloads, then the
thumbnail.
Status `missing` means Viber never downloaded it on this machine: opening the
message in Viber downloads it.
Files of a copied profile are looked up in `<copy>/ViberDownloads` and
`<copy>/<phone>/Thumbnails` (or `--downloads DIR`).

## Rules

* Never write to the original profile: the code copies `viber.db` with its
  `-wal`/`-shm` to a temporary directory and opens only the copy.
  Keep it that way.
* The history is private: do not print whole chats into shared places, do not
  commit decrypted copies (`*.db` is ignored by git).
* The tool cannot send messages and must not try.

## Code

Rust, `src/`:

* `main.rs` - clap commands, text/tsv/json output of each command.
* `platform.rs` - what differs between the platforms: profile, cache and Viber
  locations, the driver, the machine id (`/etc/machine-id`, `IOPlatformUUID`),
  the environment of the helper (`LD_LIBRARY_PATH` or `DYLD_FRAMEWORK_PATH`),
  release file names (`linux-x86_64`, `macos-arm64`).
* `profile.rs` - profile directory, accounts in `config.db` (unencrypted),
  machine-id, owner, downloads folders.
* `keys.rs` - key candidates, see `docs/keys.md`.
* `decrypt.rs` - the helper (local build, prebuilt download, build), snapshot,
  key search, export, cache.
  The binary carries `native/viber_see.cpp`, `native/build.sh` and
  `native/prebuilt.json`, so it needs no checkout; a local helper build is
  marked with the sha256 of its source (`viber_see.source-sha256`) and used
  only while it matches.
* `data.rs` - queries and message decoding for both schemas; `Attachments`.
* `fetch.rs` - `get-viber`: the `.deb` (ar, control and data tars) is read as
  a stream, only the driver and the Qt libraries are written, `ldd` checks
  that nothing is missing.
* `setup.rs` - `install`, `upgrade`, `uninstall`; `net.rs` - HTTPS.
* `out.rs` - output formats: JSON Lines, TSV quoted like a CSV writer,
  text.
* `db.rs`, `paths.rs`, `error.rs` - SQLite values, paths, the error type.

Helper and releases:

* `native/viber_see.cpp` - Qt program: `check` a key or `export` the whole
  database to a plain file (tables with their original definitions and
  data, `sqlite_sequence`, indexes, views, triggers); the key comes in
  `VIBER_HEXKEY`.
* `native/build.sh` - Linux: builds it against `<viber>/lib` Qt with an rpath
  (`VIBERSEE_RPATH=` - without, as in the release); macOS: against a Qt SDK
  (`QT_DIR`, Qt 6.10 - the oldest among Viber 27 and 29, Qt is backward
  compatible) with an rpath to the frameworks of `Viber.app`.
* `native/prebuilt.json` - per platform the url and sha256 of the released
  helper, and the sha256 of the source it was built from.
* `viber_see` loads the Qt of Viber through `LD_LIBRARY_PATH` and
  `QT_PLUGIN_PATH` set in `decrypt::run_helper`.
* `.github/workflows/helper.yml` - on a tag `helper-N` builds `viber_see`
  for every platform (Linux on the oldest supported Ubuntu, macOS on
  `macos-latest` (arm64) with the Qt SDK from aqt), attests the files and publishes them
  as one release. After changing `native/viber_see.cpp`: push a new tag, then
  put the urls, the sha256 and the sha256 of the source into
  `native/prebuilt.json`; until then a changed source is built locally.
* `.github/workflows/release.yml` - on a tag `X.Y.Z` without a prefix (the version in
  `Cargo.toml`) builds the static musl binary for Linux and the macOS binary,
  attests them and publishes them as one release;
  `viberdb upgrade` finds the newest version tag (the first Rust release was
  still tagged `v0.3.0`); `helper-N` releases are published with
  `--latest=false`, so `releases/latest` is always a viberdb release.
* `.github/workflows/test.yml` - fmt, clippy, tests on every push and PR.
* Actions are pinned to commit SHAs with the version in a comment;
  `.github/dependabot.yml` updates them and the crates monthly.

Why the helper works this way:

* The plain copy is made with `ATTACH DATABASE ... AS plain KEY ''` and
  copying the tables, not with `PRAGMA hexrekey=''`: that one re-encrypts the
  file in place, slowly, and would change the database.
* Each table is created from its `sqlite_master.sql` in the `plain` schema
  and filled with `INSERT ... SELECT *`; a definition that does not work
  there falls back to `CREATE TABLE AS SELECT` (data kept, keys lost, a note
  on stderr). Triggers come last, so they do not fire while copying.
* `-DQT_NO_VERSION_TAGGING`: the Qt headers of the distribution are newer than
  the Qt libraries inside Viber; without it the helper needs a Qt version tag
  that those libraries do not have.

Checks: `cargo test` (`tests/smoke.rs` runs on the local profile and does
nothing where there is none), `cargo clippy --all-targets -- -D warnings` and
`cargo fmt --check` clean.
Style: few common crates, small functions, no `unwrap` outside tests, English
comments and docs.
