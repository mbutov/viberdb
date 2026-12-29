---
title: "Viber profiles, copies and moving the history"
description: "Read a Viber Desktop profile of another account or another computer with viberdb, and move the Viber history to a new computer."
---

# Profiles and copies

viberdb reads your own Viber history.

* By default it uses the profile of the current user: `~/.ViberPC` (Linux),
  `~/Library/Application Support/ViberPC` (macOS), `%APPDATA%\ViberPC` (Windows).
* A profile of another account on the same machine: `--profile DIR` (read access is needed).
* A profile from another machine: copy it and pass the copy with `--profile DIR`. The key depends on
  the machine id of the machine where Viber wrote the database ([how](keys.md)): put it into the copy
  as `DIR/machine-id`, or pass `--machine-id`.

What to copy from another Linux machine (close Viber there first, so that the database and its WAL
match):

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

The machine id elsewhere: macOS `ioreg -rd1 -c IOPlatformExpertDevice` (`IOPlatformUUID` as printed),
Windows `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid` (with or without the dashes: viberdb also
tries it without them).

## Moving the history into another Viber

viberdb never writes into a Viber profile, but `decrypt -o FILE` gives the history as a plain SQLite
file, and Viber takes such a file in place of its own database. To move the history into another
installation of the same account (a new computer, a reinstalled system, a profile that viberdb does
not open by itself):

1. `viberdb decrypt -o viber-plain.db` on the old profile (or a copy of it, `--profile DIR`).
2. Install Viber on the new machine, activate the same account, then quit Viber (from the tray icon:
   closing the window is not enough).
3. In the new profile keep a copy of `<phone>/viber.db`, then delete `viber.db`, `viber.db-wal` and
   `viber.db-shm` of the account and put `viber-plain.db` there as `viber.db`.
4. Start Viber: it opens the file and encrypts it with the key of the new machine.

Only a file made from a profile fits here. **Do not put a history of a backup copy** (`history-N.db` of
`backup`, or `viberdb --backup DIR decrypt -o FILE`) **into Viber**: it has no triggers of Viber, so Viber would leave the
rows of deleted messages behind; it has tables of viberdb that Viber does not know; the messages carried
over from other sources may have ids below zero, which Viber never gives. To bring its history back use
[`restore`](backup.md#bringing-the-history-of-a-backup-copy-back-into-viber).

Checked with Windows Viber 29.9.2 on an activated profile (2026-12-24): the history was kept and the
file was encrypted with the machine-id key on the first start. Checked from another machine and an
older Viber (2026-12-25): the history of macOS Viber 29.9.2 (schema 85) put into an activated Windows
profile of Viber 29.11 of the same account: Viber updated it to schema 86 and encrypted it with the key
of the Windows machine, every message was there. Received files are not in the database: copy
`ViberDownloads` too. Not checked: a database of a newer Viber put under an older one (an older Viber
does not update a newer schema; do not do it). Keep the copy from step 3 until the history looks right.
