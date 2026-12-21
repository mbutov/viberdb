# viberdb

[Русская версия](README.ru.md)

Read-only command line access to the local database of Viber Desktop for
Linux, macOS (Apple Silicon) and Windows: chats, messages, contacts and received
files.

Viber keeps its history in `<profile>/<phone>/viber.db`, an SQLite database
encrypted with SQLite SEE; the profile is `~/.ViberPC` on Linux,
`~/Library/Application Support/ViberPC` on macOS and `%APPDATA%\ViberPC` on
Windows.
`viberdb` derives the key, opens a snapshot of the database with the SQLite
driver shipped with Viber itself and works on a decrypted copy.
The live database of a running Viber is never opened or modified.

## Installation

viberdb is one binary from the
[releases](https://github.com/mbutov/viberdb/releases):
`viberdb-linux-x86_64` (static), `viberdb-macos-arm64` or
`viberdb-windows-x86_64.exe`.
It works without installation (on macOS take `viberdb-macos-arm64`):

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb uninstall && rm viberdb   # when done: removes the cache with decrypted copies
```

To keep it as a command:

```bash
./viberdb install        # copies itself into ~/.local/bin (or --dir DIR)
viberdb upgrade          # the newest release, checked by sha256 (--version X.Y.Z for another)
viberdb uninstall        # removes the command and ~/.cache/viberdb (--keep-cache to keep it)
```

On Windows (PowerShell):

```powershell
curl.exe -fsSLo viberdb.exe https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe
.\viberdb.exe info
.\viberdb.exe install   # into %LOCALAPPDATA%\Programs\viberdb; add it to PATH
```

On Linux without an installed Viber run `viberdb get-viber` once; on macOS
and Windows install Viber Desktop as usual.
On other architectures build it: `cargo install --git https://github.com/mbutov/viberdb`.

## Requirements

* The SQLite driver of Viber Desktop (`plugins/sqldrivers/libqsqlite.so`)
  and its Qt libraries: it is the only code that can decrypt the database.
  Either Viber is installed (`/opt/viber`, or `--viber-dir`), or
  `viberdb get-viber` downloads the latest `.deb` from the Viber CDN (about
  150 MB) and unpacks only these libraries (about 50 MB) into
  `~/.cache/viberdb/viber/`; only the latest package is kept.
  An installed Viber is used first.
  Checked with Viber 27.3 and 29.7; the driver of 29.7 also opens databases
  of 27.3.
* macOS: Viber Desktop in `/Applications/Viber.app` (or `--viber-dir`); its
  driver (`Contents/PlugIns/sqldrivers/libqsqlite.dylib`) and Qt frameworks are
  used. Checked with Viber 29.9.2.
* Windows: Viber Desktop in `%LOCALAPPDATA%\Viber` (or `--viber-dir`); its
  driver (`plugins\sqldrivers\qsqlite.dll`) and Qt DLLs are used. Checked with
  Viber 29.9.2 and the Qt of 27.3.0.
* Nothing else on x86_64 Linux, Apple Silicon macOS and x86_64 Windows: `viberdb` is one binary, and the small Qt
  helper `viber_see` (it loads the Viber driver) is downloaded on first use
  from the [releases](https://github.com/mbutov/viberdb/releases) of this
  repository and checked against the sha256 in `helper/prebuilt.json`.
  Both are built by the workflows `.github/workflows/release.yml` and
  `helper.yml`, with build provenance attestations
  (`gh attestation verify <file> --repo mbutov/viberdb`).
* Only when the download is not possible, on another architecture, or after a
  change of `helper/viber_see.cpp`, the helper is built locally: this needs
  `g++` and the Qt 6 headers of the distribution (Arch `qt6-base`,
  Debian/Ubuntu `qt6-base-dev`); on macOS clang (Command Line Tools) and a Qt 6
  SDK (`aqt install-qt mac desktop 6.10.2 clang_64 --outputdir ~/Qt --archives
  qtbase`, or `QT_DIR`); on Windows MSVC (Build Tools with C++) and a Qt 6
  SDK for MSVC (`aqt install-qt windows desktop 6.10.2 win64_msvc2022_64
  --outputdir C:\Qt --archives qtbase`), built by `helper\build.ps1`.
  `viberdb build-helper` builds it locally on purpose.
* Building viberdb itself (no release for the machine, or development):
  Rust 1.85 or newer and a C compiler (`cargo build --release`).

## Usage

```bash
viberdb get-viber                     # only when Viber is not installed
viberdb info                          # profile, account, key scheme
viberdb chats --limit 20              # chats, newest first
viberdb messages "Family" --last 50
viberdb messages +375291234567 --since 2026-08-01
viberdb search "счёт" --chat 23
viberdb attachments 23 --copy-to ./files
viberdb --format json messages 23 > chat.jsonl
viberdb sql "select count(*) from Events"
viberdb decrypt -o viber-plain.db     # plain SQLite copy for other tools
```

A chat is given by its id, its exact name, a unique part of the name or,
for a direct chat, the phone number of the other person.
Times are local, `YYYY-MM-DD[ HH:MM[:SS]]`.
Output formats: `text` (default), `tsv`, `json` (JSON Lines).

From a checkout of this repository: `cargo run --release -- <command>`.

## Profiles

`viberdb` reads your own Viber history.

* By default it uses the profile of the current user, `~/.ViberPC`,
  `~/Library/Application Support/ViberPC` or `%APPDATA%\ViberPC`.
* If your history is in a profile of another account on the same machine,
  pass it with `--profile /home/<user>/.ViberPC` (read access is needed).
* If your history is on another machine, copy the profile from it and pass
  the copy with `--profile DIR`.
  The key depends on the machine id of the machine where Viber wrote the
  database (Linux `/etc/machine-id`, macOS `IOPlatformUUID`, Windows
  `MachineGuid` without dashes, see `docs/keys.md`), so put it into the copy as
  `DIR/machine-id`, or pass `--machine-id`.
  On the machine where `viberdb` runs, Viber must be installed or fetched
  with `viberdb get-viber`.

What to copy from the other machine:

```bash
mkdir -p copy/<phone>
scp host:.ViberPC/config.db copy/
scp host:.ViberPC/<phone>/viber.db copy/<phone>/
scp host:.ViberPC/<phone>/viber.db-wal copy/<phone>/
ssh host cat /etc/machine-id > copy/machine-id
# optional: received files and thumbnails
rsync -a host:Documents/ViberDownloads/ copy/ViberDownloads/
rsync -a host:.ViberPC/<phone>/Thumbnails/ copy/<phone>/Thumbnails/
```

## Privacy

Decrypted copies contain the whole message history.
The cache `~/.cache/viberdb/<phone>.db` is created with mode 600 and is
refreshed only when `viber.db` changes; delete it when it is not needed.

## Documentation

* `AGENTS.md` - how coding agents should use and change the tool;
  [`llms.txt`](https://mbutov.github.io/viberdb/llms.txt) - the short version
  for agents and language models.
* `docs/keys.md` - how the key is derived.
* `docs/schema.md` - tables and codes of the Viber database.

The Viber libraries are downloaded from the Viber CDN on the user's machine;
they are not part of this repository and are not redistributed.

## License

[MIT](LICENSE)
