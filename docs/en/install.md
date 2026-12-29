---
title: "Install viberdb"
description: "Install viberdb on Linux, macOS (Apple Silicon) or Windows: one binary, npm or cargo; checking a download, new versions, the supported versions of Viber."
---

# Installation

viberdb is one binary from the [releases](https://github.com/mbutov/viberdb/releases). It works
without installation: download, run, delete.

!!! example "Or tell an agent with a terminal (Claude Code, Codex, Gemini CLI)"
    ```text
    Install viberdb as described in https://mbutov.github.io/viberdb/llms.txt and connect its skill.
    ```

    The agent downloads the binary of the platform, makes it a command and connects the skill.

The latest release:

- [Linux x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64)
- [macOS Apple Silicon](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64)
- [Windows x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)

=== "Linux"

    ```bash
    curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
    chmod +x viberdb
    ./viberdb info
    ```

=== "macOS"

    ```bash
    curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64
    chmod +x viberdb
    ./viberdb info
    ```

=== "Windows"

    ```powershell
    curl.exe -fsSLo viberdb.exe https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe
    .\viberdb.exe info
    ```

To keep it as a command:

```bash
./viberdb install        # into ~/.local/bin (Windows: %LOCALAPPDATA%\Programs\viberdb), or --dir DIR
viberdb upgrade          # the newest release, checked by sha256 (--version X.Y.Z for another one)
viberdb uninstall        # removes the command and the cache with the decrypted copies (--keep-cache keeps it)
```

`install` also puts a "viberdb" shortcut where the system lists programs (the Start menu on Windows,
`~/Applications` on macOS, the applications menu of the desktop on Linux): it opens the
[web interface](web.md) of the history; `uninstall` takes it away. On Windows a double click on the
downloaded `viberdb-windows-x86_64.exe` opens it too, without installing; `viberdb` with no command in a
terminal names `viberdb web`. `install` and `upgrade` end with how to open the history; the first command in a
terminal says it once.

On Windows `install` adds `%LOCALAPPDATA%\Programs\viberdb` to the PATH of the user (not the system PATH),
unless it is there already: terminals opened after it find `viberdb`, the one it ran in does not.
`uninstall` takes that entry out again. A directory of `--dir` is not added: the note names it.

After using it without installation, remove the cache too: `./viberdb uninstall && rm viberdb`.

With Node.js 18 or newer, npm brings the binary itself (the package [`viberdb`](https://www.npmjs.com/package/viberdb)
runs the binary of its platform, which comes as an optional dependency; nothing runs at install time):

```bash
npx viberdb info                 # once, without installing
npm install -g viberdb           # as the command viberdb; update: npm update -g viberdb
```

A viberdb from npm is updated by npm: `viberdb upgrade` says so and changes nothing, and the line about a
new version names `npx viberdb@latest` and `npm update -g viberdb`.


On other architectures build it: `cargo install --git https://github.com/mbutov/viberdb`
(Rust 1.89 or newer and a C compiler).

## Checking a download

The binaries are not code-signed yet ([#154](https://github.com/mbutov/viberdb/issues/154)). Every
release carries `SHA256SUMS` and a build provenance attestation of GitHub: it proves that the file was
built by the release workflow of this repository from the commit of the tag.

```bash
curl -fsSL https://github.com/mbutov/viberdb/releases/latest/download/SHA256SUMS   # the line of the platform
sha256sum viberdb                                   # macOS: shasum -a 256 viberdb; Windows: Get-FileHash viberdb.exe
gh attestation verify viberdb --repo mbutov/viberdb # needs the GitHub CLI
```

The npm packages are published by the same workflow, with the provenance of npm (shown on the page of the
package).

Windows and macOS warn about an unsigned binary that came through a browser (it carries the mark of a
download from the internet); `curl`, npm and `viberdb upgrade` leave no such mark:

- Windows: SmartScreen shows "Windows protected your PC": "More info", then "Run anyway". Or remove the
  mark: `Unblock-File viberdb.exe`.
- macOS may refuse to open the file. Remove the mark: `xattr -d com.apple.quarantine viberdb`, or allow it
  in System Settings, Privacy & Security, "Open Anyway", after the first try. A browser also drops the
  execute bit: `chmod +x viberdb`.

## New versions

Once in 7 days a command starts a check for a new release in the background: it asks GitHub where
`releases/latest` leads, as `upgrade` does, and sends nothing about the user or the history. The
command itself does not wait for it. When a newer release is out, the next commands print one line on
stderr until you upgrade:

```text
viberdb: version 0.9.0 is out (this is 0.8.0); update: viberdb upgrade
```

`info` shows the check in `update`: whether it is on, the period, the config file, the newest release
seen. The period is set in `config.toml` (`~/.config/viberdb/` or `$XDG_CONFIG_HOME/viberdb/` on Linux,
`~/Library/Application Support/viberdb/` on macOS, `%APPDATA%\viberdb\` on Windows; `VIBERDB_CONFIG`
names another file); only `install --service` writes it (the table `[backup]`):

```toml
[update]
# days between the checks; 0 turns the check off
check_days = 7
```

`VIBERDB_NO_UPDATE_CHECK=1` turns the check off whatever the config says. `docs`, `install`, `upgrade`
and `uninstall` neither check nor print the line.
## What it needs

* A Viber profile: the one of this machine, or a copy of one from another machine (see
  [Profiles and copies](profiles.md)).
* Nothing else: Viber itself, its libraries and the network are not needed. The binary decrypts the
  database with its own code and carries its documentation; `install` writes the documentation into
  `~/.local/share/viberdb` (Windows: next to `viberdb.exe`).

viberdb reads the databases of Viber 13.3 to 29.7 on Linux, 18.6 to 29.9.2 on macOS and 13.9 to 29.11
on Windows (checked on live profiles; which formats, see the table of versions). The databases of
Windows Viber from 13.9 to 27.3 were studied version by version: their schemas and transitions are on
[Viber versions](versions.md). A Windows profile made by Viber 21.6-26.0 keeps a key from the SID of
the Windows user even after updates to 29.x: viberdb tries the SID of the current user by itself, a
copy from another machine needs `--user <SID>` (see [Keys](keys.md)).
