# AGENTS.md

## What this is

`viberdb` gives read-only access to the history of Viber Desktop for Linux:
chats, messages, contacts, attachments.
Use it instead of opening `viber.db` directly: the file is encrypted with
SQLite SEE and only the driver shipped with Viber can open it.

## Running

* `viberdb <command>` when installed (`install.sh`: sources in
  `~/.local/share/viberdb`, command in `~/.local/bin`), or
  `bin/viberdb <command>` from a checkout.
* Viber's SQLite driver is taken from `/opt/viber`; without an installed
  Viber run `viberdb get-viber` once: it downloads the latest `.deb` and
  unpacks the driver and Qt into `~/.cache/viberdb/viber/<version>/`
  (`current` points to the latest; `--force` downloads again).
  Do not download it when `/opt/viber` exists.
* First run downloads the released `viber_see` (sha256 in
  `native/prebuilt.json`) into `~/.cache/viberdb/bin/prebuilt/`, or builds
  `native/viber_see.cpp` when that is not possible (needs `g++` and Qt 6
  headers), and decrypts `viber.db` into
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
* `search TEXT [--chat CHAT] [--since T] [--limit N]` - case-insensitive
  substring search in text and metadata, newest first.
* `attachments CHAT [--copy-to DIR] [--missing]` - where the files of a chat
  are on disk; copies them as `DIR/YYYY-MM/<time>_<sender>.<ext>`.
* `sql QUERY` - any read-only SQL on the decrypted copy.
* `decrypt [-o FILE]` - write a plain SQLite copy for other tools.
* `build-helper` - build the native helper locally; a local build is used
  instead of the released one.
* `get-viber [--force]` - download the latest Viber `.deb` when Viber is not
  installed; prints the directory, the version and whether it downloaded.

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
(with `--reactions`; text names the token of the liked message), or
`typeN` for unknown codes.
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

The Python package is being replaced by a Rust program (issue #28), stage by
stage; until the switch both live here and print the same output.

* Rust: `src/` (`cargo build`, `cargo test`), the same commands and modules
  as the Python package (`profile`, `keys`, `decrypt`, `data`, `out`,
  `main`); `get-viber` is not ported yet.
  The binary carries `native/viber_see.cpp`, `native/build.sh` and
  `native/prebuilt.json` inside, so it needs no checkout; a local helper
  build is marked with the sha256 of its source
  (`viber_see.source-sha256`).
  It shares the cache with the Python version.
* Output must stay byte for byte the same as the Python version: JSON with
  `", "` and `": "` separators, TSV quoted like Python's `csv`, `True` and
  `False` in TSV and text.

* `viberdb/profile.py` - profile directory, accounts in `config.db`
  (unencrypted), machine-id, owner, downloads folders.
* `viberdb/keys.py` - key candidates, see `docs/keys.md`.
* `viberdb/decrypt.py` - snapshot, key search, export, cache.
* `viberdb/data.py` - queries and message decoding; `Attachments`.
* `viberdb/cli.py` - argparse commands and output formats.
* `native/viber_see.cpp` - Qt program: `check` a key or `export` all tables
  and indexes to a plain file; the key comes in `VIBER_HEXKEY`.
* `native/build.sh` - builds it against `<viber>/lib` Qt with an rpath
  (`VIBERSEE_RPATH=` - without, as in the release).
* `.github/workflows/helper.yml` - on a tag `helper-N` builds `viber_see` on
  the oldest supported Ubuntu, attests it and publishes it as a release asset.
  After changing `native/viber_see.cpp`: push a new tag, then put the asset
  url, its sha256 and the sha256 of the source into `native/prebuilt.json`;
  until then a changed source is built locally.
* `viber_see` loads the Qt of Viber through `LD_LIBRARY_PATH` and
  `QT_PLUGIN_PATH` set in `decrypt.run_helper`.
* `viberdb/fetch.py` - `get-viber`: the `.deb` (ar, control and data tars)
  is read with the standard library, only the driver and the Qt libraries are
  written, `ldd` checks that nothing is missing.

Why the helper works this way:

* The plain copy is made with `ATTACH DATABASE ... AS plain KEY ''` and
  copying the tables, not with `PRAGMA hexrekey=''`: that one re-encrypts the
  file in place, slowly, and would change the database.
* `-DQT_NO_VERSION_TAGGING`: the Qt headers of the distribution are newer than
  the Qt libraries inside Viber; without it the helper needs a Qt version tag
  that those libraries do not have.

Checks: `python3 -m unittest discover -s tests -t .` (the smoke test runs only
where a Viber profile exists) and `cargo test`; `cargo clippy --all-targets`
and `cargo fmt --check` clean.
Style: standard library only, Python 3.9+, small functions, English
comments and docs.
