# AGENTS.md

## What this is

`viberdb` gives read-only access to the history of Viber Desktop for Linux,
macOS (Apple Silicon) and Windows: chats, messages, contacts, attachments.
Use it instead of opening `viber.db` directly: the file is encrypted with
SQLite SEE and only the driver shipped with Viber can open it.

## Running

* `viberdb <command>` when installed, `./viberdb <command>` for a downloaded
  release binary, or `cargo run --release -- <command>` from a checkout.
  `install` copies the binary into `~/.local/bin`, `upgrade` replaces it with
  the newest release, `uninstall` removes it and `~/.cache/viberdb`.
* Profile: `~/.ViberPC` (Linux), `~/Library/Application Support/ViberPC`
  (macOS), `%APPDATA%\ViberPC` (Windows). Cache: `~/.cache/viberdb`, on macOS
  `~/Library/Caches/viberdb`, on Windows `%LOCALAPPDATA%\viberdb`.
* Viber's SQLite driver is taken from `/opt/viber`, `/Applications/Viber.app`
  or `%LOCALAPPDATA%\Viber`;
  on Linux without an installed Viber run `viberdb get-viber` once: it downloads the latest `.deb` and
  unpacks the driver and Qt into `~/.cache/viberdb/viber/<version>/`
  (`current` points to it, older versions are removed; `--force` downloads
  again; without network the existing copy is used).
  Do not download it when `/opt/viber` exists.
* The release binary carries `viberdb-unsee`; a binary built from the
  sources builds `unsee/unsee.cpp` on first use (needs `g++` and Qt 6
  headers; on macOS clang and a Qt 6 SDK; on Windows MSVC and a Qt 6 SDK,
  `unsee\build.ps1`). First run decrypts `viber.db` into
  `~/.cache/viberdb/<phone>.db`; later runs reuse the cache until `viber.db`
  or its WAL changes (`--refresh` forces a new copy; `--max-age SECONDS` or
  `VIBERDB_MAX_AGE` reuses a younger copy even after a change).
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
* `watch [--chat CHAT]... [--reactions] [--since CURSOR|AGE|TIME]` - follow a
  running Viber, one event record per line (`event`: message, edited,
  reaction, deleted; `cursor`) until stopped; `events --after CURSOR` - one
  batch after a cursor, the last line is the new cursor. Run them only when
  the user asked to follow Viber, and stop `watch` when the task is over.
* `decrypt [-o FILE] [--force]` - write a plain SQLite copy for other tools
  (never inside the Viber profile; an existing file is replaced only when it
  is an SQLite database, or with `--force`); later
  `--plain FILE` reads such a copy without a profile (`--account PHONE`
  names the owner, default contact 1).
* `build-helper` - build viberdb-unsee locally; a local build is used
  instead of the released one.
* `get-viber [--force]` - download the latest Viber `.deb` when Viber is not
  installed; prints the directory, the version and whether it downloaded.
* `docs [--full]` - `llms.txt` (or `llms-full.txt`) from the binary.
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
`payload_path`, `thumbnail_path`, `edited`, and `local_path` with `--files`.
An edit is an event of its own (`Info.edit.token` names the original, which
already has the new text): it is left out when the original is in the history.

`type`: text, photo, video, sticker, location, voice, formatted, link,
contact (text is name and phone), file, pin, deleted, service, call, reaction
(with `--reactions`; text names the token of the liked message),
`typeN` for unknown codes, or `unknown` when the message has no type.
Codes and table layout: `docs/en/schema.md`.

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
* `bundle.rs`, `build.rs` - the files the binary carries: viberdb-unsee built
  from the same source in the same release job (when the build gets
  `VIBERDB_BUNDLE_UNSEE`) and the documentation (`llms.txt`, `llms-full.txt` from `docs/en`). Without
  installation viberdb-unsee goes into `<cache>/bin/bundled/<sha>/`; `install`
  writes the files into the data directory (`~/.local/share/viberdb`,
  Windows the installation directory), `uninstall` removes it. Order of
  viberdb-unsee: a local build, the installed one, the bundled one, else a new local
  build (announced on stderr). A viberdb-unsee file
  is used only when its mark (`viberdb-unsee.source-sha256`) names the unsee
  source this binary carries.
* `platform.rs` - what differs between the platforms: profile, cache and Viber
  locations, the driver, the machine id (`/etc/machine-id`, `IOPlatformUUID`,
  `MachineGuid` without dashes), the environment of viberdb-unsee
  (`LD_LIBRARY_PATH`, `DYLD_FRAMEWORK_PATH`, `PATH`), release file names
  (`linux-x86_64`, `macos-arm64`, `windows-x86_64`).
  Unix-only code (file modes, umask, the passwd owner, `get-viber`) is under
  `cfg(unix)`; on Windows the files of the user are private by their ACL.
* `profile.rs` - profile directory, accounts in `config.db` (unencrypted),
  machine-id, owner, downloads folders.
* `keys.rs` - key candidates, see `docs/en/keys.md`.
* `decrypt.rs` - viberdb-unsee (see the order above), snapshot, key search,
  plain copy (decrypt in place, else export), cache. The binary carries `unsee/unsee.cpp`, `unsee/build.sh`
  and `unsee/build.ps1`, so a local build needs no checkout.
* `data.rs` - queries and message decoding for both schemas; `Attachments`;
  `Cursor` (last EventID and, 29.x, last ReactionID - both AUTOINCREMENT),
  `after()` and `recent()` for following the history.
* `watch.rs` - `watch` and `events`: event records, deletions noticed by
  comparing the last messages of two copies. A watcher looks at the size and
  mtime of viber.db and its WAL every `--interval` seconds and takes a new
  copy only after a change; several watchers share the cached copy (one
  decryption per change). How Viber records edits and deletions:
  `docs/en/schema.md`.
* `fetch.rs` - `get-viber`: the `.deb` (ar, control and data tars) is read as
  a stream, only the driver and the Qt libraries are written, `ldd` checks
  that nothing is missing.
* `setup.rs` - `install`, `upgrade`, `uninstall`; `net.rs` - HTTPS.
* `out.rs` - output formats: JSON Lines, TSV quoted like a CSV writer,
  text.
* `db.rs`, `paths.rs`, `error.rs` - SQLite values, paths, the error type.

Helper and releases:

* `unsee/unsee.cpp` - Qt program: `check` a key, `decrypt` a snapshot in
  place (`PRAGMA rekey=''`), or `export` the whole database to a plain file
  (tables with their original definitions and data, `sqlite_sequence`,
  indexes, views, triggers); the key comes in `VIBER_HEXKEY`.
* `unsee/build.sh` - Linux: builds it against `<viber>/lib` Qt with an rpath
  (`VIBERSEE_RPATH=` - without, as in the release); macOS: against a Qt SDK
  (`QT_DIR`, Qt 6.10 - the oldest among Viber 27 and 29, Qt is backward
  compatible) with an rpath to the frameworks of `Viber.app`.
* `unsee/build.ps1` - Windows: MSVC (found with vswhere) against a Qt SDK
  (`QT_DIR`, Qt 6.10 for MSVC); at run time the Qt DLLs of Viber via `PATH`.
* `viberdb-unsee` loads the Qt of Viber through `LD_LIBRARY_PATH` and
  `QT_PLUGIN_PATH` set in `decrypt::run_unsee`.
* `.github/workflows/release.yml` - one tag `X.Y.Z` without a prefix (the
  version in `Cargo.toml`) releases everything: per platform it builds
  viberdb-unsee (Linux on the oldest supported Ubuntu against the Qt of the Viber
  package, macOS on `macos-latest` and Windows on `windows-latest` against the
  Qt 6.10 SDK from aqt), then viberdb with it inside (Linux static musl,
  Windows with the C runtime inside); the release has `viberdb-*`,
  `SHA256SUMS` and attestations, viberdb-unsee only inside viberdb. On a pull request that changes viberdb-unsee, the platform code
  or the workflow it only builds (the files stay as artifacts).
  `viberdb upgrade` finds the newest version tag (the first Rust release was
  still tagged `v0.3.0`). There are no `helper-N` releases any more
  (`helper-4` was the last).
* `.github/workflows/test.yml` - fmt, clippy, tests on every push and PR.
* Actions are pinned to commit SHAs with the version in a comment;
  `.github/dependabot.yml` updates them and the crates monthly.

Why viberdb-unsee works this way:

* The plain copy is the snapshot itself, decrypted in place: the WAL goes into
  the file (`journal_mode=DELETE`), then with no journal and no syncs
  (`journal_mode=OFF`, `synchronous=OFF` - the snapshot is ours and made
  again on any failure) `PRAGMA rekey=''` writes every page without
  encryption. 4 times faster than copying the tables (0.8 s against 3.6 s for
  70 MB), and the copy is the same database page by page. Only when that
  fails (code 4) the tables are copied with `ATTACH DATABASE ... AS plain
  KEY ''`.
* Each table is created from its `sqlite_master.sql` in the `plain` schema
  and filled with `INSERT ... SELECT *`; a definition that does not work
  there falls back to `CREATE TABLE AS SELECT` (data kept, keys lost, a note
  on stderr). Triggers come last, so they do not fire while copying.
* `-DQT_NO_VERSION_TAGGING`: the Qt headers of the distribution are newer than
  the Qt libraries inside Viber; without it viberdb-unsee needs a Qt version tag
  that those libraries do not have.

Documentation for people is the site https://mbutov.github.io/viberdb/
(`docs/en/`, `docs/ru/`, `zensical.en.toml`, `zensical.ru.toml`,
`.github/workflows/site.yml`: the newest release at the root, master under
`/dev/`, Russian under `/ru/`). Change both languages in the same PR: the
pages and their headings must match (`tests/docs.rs`).
`llms.txt` (published at https://mbutov.github.io/viberdb/llms.txt) is the
short version of this file for agents outside the repository; keep both in
step (`tests/docs.rs` checks that they name every command). README and
README.ru are short and point to the site.

Checks: `cargo test` (`tests/smoke.rs` runs on the local profile and does
nothing where there is none), `cargo clippy --all-targets -- -D warnings` and
`cargo fmt --check` clean.
Style: few common crates, small functions, no `unwrap` outside tests, English
comments and docs.
