# viberdb

[Русская версия](README.ru.md)

Read-only command line access to the local database of Viber Desktop for
Linux: chats, messages, contacts and received files.

Viber keeps its history in `~/.ViberPC/<phone>/viber.db`, an SQLite database
encrypted with SQLite SEE.
`viberdb` derives the key, opens a snapshot of the database with the SQLite
driver shipped with Viber itself and works on a decrypted copy.
The live database of a running Viber is never opened or modified.

## Requirements

* The SQLite driver of Viber Desktop (`plugins/sqldrivers/libqsqlite.so`)
  and its Qt libraries: it is the only code that can decrypt the database.
  Either Viber is installed (`/opt/viber`, or `--viber-dir`), or
  `viberdb get-viber` downloads the latest `.deb` from the Viber CDN (about
  150 MB) and unpacks only these libraries (about 50 MB) into
  `~/.cache/viberdb/viber/`, keeping the `.deb` there.
  An installed Viber is used first.
  Checked with Viber 27.3 and 29.7; the driver of 29.7 also opens databases
  of 27.3.
* Python 3.9 or newer, standard library only.
* `g++` and the Qt 6 headers of the distribution (Arch `qt6-base`,
  Debian/Ubuntu `qt6-base-dev`) for the small native helper.
  It is built automatically on first use into `~/.cache/viberdb/bin/`.

## Usage

```bash
bin/viberdb get-viber                     # only when Viber is not installed
bin/viberdb info                          # profile, account, key scheme
bin/viberdb chats --limit 20              # chats, newest first
bin/viberdb messages "Family" --last 50
bin/viberdb messages +375291234567 --since 2026-08-01
bin/viberdb search "счёт" --chat 23
bin/viberdb attachments 23 --copy-to ./files
bin/viberdb --format json messages 23 > chat.jsonl
bin/viberdb sql "select count(*) from Events"
bin/viberdb decrypt -o viber-plain.db     # plain SQLite copy for other tools
```

A chat is given by its id, its exact name, a unique part of the name or,
for a direct chat, the phone number of the other person.
Times are local, `YYYY-MM-DD[ HH:MM[:SS]]`.
Output formats: `text` (default), `tsv`, `json` (JSON Lines).

`bin/viberdb` runs the package from the checkout.
It can be linked into the `PATH`: `ln -s "$PWD/bin/viberdb" ~/.local/bin/`.

## Profiles

`viberdb` reads your own Viber history.

* By default it uses the profile of the current user, `~/.ViberPC`.
* If your history is in a profile of another account on the same machine,
  pass it with `--profile /home/<user>/.ViberPC` (read access is needed).
* If your history is on another machine, copy the profile from it and pass
  the copy with `--profile DIR`.
  The key depends on `/etc/machine-id` of the machine where Viber wrote the
  database, so copy that file into the copy as `DIR/machine-id`, or pass
  `--machine-id`.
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

* `AGENTS.md` - how coding agents should use and change the tool.
* `docs/keys.md` - how the key is derived.
* `docs/schema.md` - tables and codes of the Viber database.

The Viber libraries are downloaded from the Viber CDN on the user's machine;
they are not part of this repository and are not redistributed.

## License

[MIT](LICENSE)
