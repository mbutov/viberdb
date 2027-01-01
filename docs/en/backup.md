---
title: "Backup copy of the Viber Desktop history"
description: "Back up the Viber Desktop history: a readable copy that keeps deleted messages, an automatic service, merging old copies, and bringing the history back into Viber."
---

# Backup copy

`viberdb backup DIR` keeps one backup copy of the history in `DIR` and brings it up to the profile on
every run. The copy is readable without the old machine, Viber, the profile or the key: the history of
each account is an ordinary SQLite file. Messages deleted in Viber stay in the copy, marked; files of
messages, thumbnails and avatars are copied once each.

```bash
mkdir -p /backup/viber
viberdb backup /backup/viber                     # from cron, e.g. every hour
viberdb backup /backup/viber --follow            # or all the time, until Ctrl+C
viberdb --backup /backup/viber chats             # read the copy like the profile
viberdb --backup /backup/viber search "invoice"
viberdb --backup /backup/viber attachments 23 --copy-to ./files
viberdb backup --check /backup/viber             # is the copy whole? --repair mends it
```

## A run of the copy

* `DIR` must exist (a disk that is not mounted fails with code 1 instead of filling the system disk);
  it is never inside the Viber profile. A non-empty directory that is not a backup yet needs
  `--force`; other files in it are left alone.
* A run prints a record per account: `account`, `path`, `state`, `messages`, `new_messages`, `files`
  (copied by this run), `missing_files` (never downloaded on this machine), `deleted`, `bytes`; exit
  code 0, nothing on stderr. A second run at the same time fails with code 1 and changes nothing.
  When the profile did not change, nothing is written; when it did, only the changed part of the history
  is, in one transaction, so an interrupted run leaves the copy readable, and the next run finishes the work.
  Copy `DIR` elsewhere when no update is running, or check the result with `backup --check`.
  When the history of the copy is missing or damaged, the run fails and changes nothing in it: put the file back
  from a snapshot, or pass `--force` to go on without what cannot be read (the damaged file stays as `history-N.db.damaged`).
* An interrupted run leaves the previous copy whole; what it wrote is extra and goes with the next run
  or `backup --check --repair`.
* A run changes the history file only when what it shows changed (a message, a chat, a contact), not for read marks
  and statuses Viber writes all the time. A whole new file (about the size of the database) comes only with a new
  schema of Viber, with messages that leave the copy, or while another program keeps the file busy. Keep a
  series of copies by date with snapshots, restic, borg or similar over `DIR`.
* `--no-files` copies only the history; `--account PHONE` only one account; an account the owner
  left stays in the copy as it was.

## What is in the copy

* What is in `DIR`: `viberdb-backup.json` (the manifest: accounts, machine, Viber and schema versions,
  every file with its size and MD5), `README.txt`, and per account `<phone>/history-<N>.db` (the
  history; the manifest names the current one), `files/`, `avatars/`, `previous/` (the history before
  Viber changed the schema of its database). The copy is not encrypted: the files are private to the
  user (0700 / 0600 on Linux and macOS); encrypting the disk or the upload is up to you.
* Messages deleted in Viber stay with their text and file and the mark in the table `ViberdbDeleted`;
  `--backup` shows it as `deleted_in_viber` and `deleted_for`. A message older than the oldest one of
  the profile is not a deletion (a profile restored in part after reinstalling), nor is a post the
  cleanup of a community removed. Reactions are those of the profile. Changes of the members of chats
  are written to `ViberdbMembers`. See [the viberdb tables](schema.md#viberdb-tables-in-a-backup-copy).
* When Viber changes the schema of its database (27.x -> 29.x), the copy follows: its history is
  translated, the previous one is kept in `previous/`. A schema viberdb does not know yet is kept in
  `unsupported/` and the run fails with code 1: upgrade viberdb. Of these databases the last one of each day
  stays, for the last 7 days; an upgraded viberdb can merge one with `backup DIR --add FILE --account PHONE`.
* Without viberdb: `sqlite3 DIR/<phone>/history-<N>.db`; `README.txt` in the copy explains it.

## The copy all the time: the service

* `--follow` keeps the copy up to date until stopped: it looks at the files of Viber every 2 seconds
  and, after Viber wrote, updates the copy as a run of `backup` would, at most once per `--every`
  seconds (1-3600, default 60) and at the latest `--every` seconds after the change. A message that
  stayed in Viber that long is in the copy even if it is deleted soon after; a run from cron misses a
  message that came and went between two runs. While Viber does not write, nothing is written. The
  records of updates that wrote something go to stdout, problems to stderr once (an absent profile or
  a disk that went away: it tries again). The first Ctrl+C or SIGTERM writes the changes not yet in
  the copy and stops; a second one stops at once (the copy stays as it was before the update).
  Without `DIR` it takes `dir` and `every` of the table `[backup]` of `config.toml`; `--log FILE`
  appends both outputs to a file, each line with the time.
* `viberdb install --service backup DIR [--every SECONDS]` runs `backup --follow` as a user service
  that starts when the user logs in, without admin rights: a systemd user unit on Linux
  (`~/.config/systemd/user/viberdb-backup.service`, log: `journalctl --user -u viberdb-backup`), a
  LaunchAgent on macOS (`~/Library/LaunchAgents/io.github.mbutov.viberdb.backup.plist`, log:
  `~/Library/Logs/viberdb-backup.log`), a task at logon on Windows (`viberdb-backup` in the Task
  Scheduler, log: `viberdb-backup.log` in the cache directory). It installs the binary (as
  `install`), writes `dir` and `every` into `[backup]` of `config.toml`, writes the definition and
  starts it; `--dry-run` prints them and changes nothing. `info` shows `service` (the file, the
  directory, the pace, whether it runs). `viberdb uninstall --service` stops and removes it and its
  keys of `[backup]` (the chat filter stays); `viberdb uninstall` removes it too. The service backs up
  the default profile of the user.
* `--web` (with `install --service`, or `[backup] web = true`, or `backup --follow --web`) makes the
  service also serve the [web interface](web.md) of its copy, on this computer, on port 8423
  (`--web-port`, `[backup] web_port`), with a secret kept next to `config.toml`; the browser keeps its access,
  so the address is [a bookmark](web.md#with-the-backup-service). `viberdb web --link` prints a link with the
  secret; `viberdb web --new-secret` replaces the secret (the old link and its sessions end). Off unless asked
  for. On Windows such a service shows its icon in the tray: a click opens the archive, its menu opens it or
  stops the backup.

## What the copy keeps

* What the owner deleted (a message deleted for themselves, a cleared chat, their own message deleted
  for everyone) stays too, unless `config.toml` says otherwise; a message someone else deleted for
  everyone always stays:

  ```toml
  [backup]
  # "all" (the default) keeps what the owner deleted, marked; "none" lets it leave the copy
  keep_own_deletions = "none"
  # or only in these chats (ids or names), whatever keep_own_deletions says
  forget_own_deletions_in = ["Family", 123]
  ```

  At the next run such a message leaves the history with its marks, reactions and copied files, also
  when an earlier run kept it; the history is then written compactly, so no free page holds its text.
  `export` follows the same settings (in `forget_own_deletions_in` a chat by its id or its exact name):
  such a message leaves `messages.jsonl`, the pages and the copied files of the export.
* Which chats the copy keeps: every chat, unless `config.toml` or the options of a run say otherwise. A
  chat is kept when `include` names it, or when its kind is in `kinds` and `exclude` does not name it.
  The kinds are `direct`, `group` and `community` (communities and channels; `chats --kind community`
  lists them). A chat is named by its id, its exact name (case aside) or the whole phone of a direct
  chat, not by a part of its name; a name that names no chat, or several, is a line on stderr.

  ```toml
  [backup]
  # only direct chats and groups (absent: every kind; [] keeps only what include names)
  kinds = ["direct", "group"]
  # these whatever their kind
  include = ["Our street"]
  # never these
  exclude = ["Shop", 123]
  ```

  `--kinds K,...` (`none`: no kind), `--include CHAT` and `--exclude CHAT` replace the three for one run.
  `backup DIR --dry-run` counts the chats and messages the filter takes and skips, and the chats of the
  copy it skips now, and changes nothing. A skipped chat gives the copy no messages, files or icons, from
  the profile or from a source of `--add`, and a change in it alone writes nothing. What the copy already
  has of a chat skipped later stays as it was, not marked deleted, until `forget` removes it. The history
  is written compactly, so no free page holds a text of a skipped chat.

## What changed since the copy

`viberdb diff DIR` shows what changed in Viber since the last update of the copy: records of
`messages` with `event` - `message` (new), `edited` (the new text, the previous one in `old_text`),
`deleted` (the content the copy kept, `deleted_for` `everyone` or `me` and `deleted_in_viber`).
`diff OLD NEW` compares two sources: two backup directories (or one restored for two dates by your
backup system), a decrypted file, a profile or its copy. Messages are matched by `token`; a change of
paths, read marks or reactions is no difference; what is gone but older than the new source, cleaned
up by a community or brought only by `--add` is not a deletion (a count on stderr). `--chat`,
`--since`, `--until`, `--reactions`; `--summary --by chat|month` counts `messages`, `edited`, `deleted`,
`deleted_everyone`, `deleted_me` with a total row. The sources are arguments: not `--backup`,
`--plain` or an MCP tool.

## Removing messages from the copy

`viberdb forget DIR` removes chosen messages from the copy for good: its current and older histories
(rewritten so that no byte of them is left), the files copied for them, and the deletion journal of
the cache. All the filters given must hold, at least one: `--chat CHAT` (repeatable), `--since`,
`--until`, `--message TOKEN` (repeatable), `--deleted-by-me` (what the owner deleted, see above);
`--dry-run` prints what would go; `--export DIR` (repeatable) removes them from that export as well
(`messages.jsonl`, the pages written anew, the copied files), and DIR of the copy may be left out then.
The text also leaves the replies that quote a forgotten message and the pins of it. A message still in Viber, or a
reply there that quotes it, comes back at the next `backup` unless it is deleted there too. What `forget` could not
clean (a database in `unsupported/`, a file it may not delete) is named on stderr, with exit code 1. An empty value, a
chat that is nowhere or a name of several chats is an error, and nothing is removed. An export knows its chats
by id and name, not by phone. In a copy of several accounts the filters apply to every account, `--account PHONE`
leaves one; a `--chat` that several accounts have (the same id is another chat in each) needs it.

More filters, for the copy only (not with `--export`): `--kind KIND` (repeatable) - the chats of a kind;
`--excluded` - the chats the chat filter of `config.toml` does not take (what got in before it);
`--from-sources` - the messages no profile showed, brought by `backup --add`; `--origin SOURCE`
(repeatable) - those one source brought, as it was given to `--add` (`info --backup` lists them in
`origins`; a copy records them since viberdb 0.11.0). A chat chosen as a whole (`--chat`, `--kind`,
`--excluded` without a filter of messages), or whose last message goes, leaves with its record, members
and icon; when the chat filter still takes such a chat, `forget` says that the next `backup` brings back
what Viber has of it. `--files-only` removes only the copied files and thumbnails of the chosen messages:
the messages stay, and `backup` does not copy those files again.

```bash
viberdb forget /backup/viber --chat "Alice" --until 2025-01-01 --dry-run
viberdb forget /backup/viber --deleted-by-me
viberdb forget /backup/viber --kind community             # every community and channel, whole
viberdb forget /backup/viber --origin /media/old-copy     # what a wrong --add brought
viberdb forget /backup/viber --chat "Family" --files-only # room: the files go, the messages stay
```

## Merging copies

`--add SOURCE` (repeatable) merges another backup copy into this one in the same run: an old copy
made before a reinstall, or the copy of another machine of the same number. What the source has and
this copy lacks is added (`added_messages`); nothing is marked deleted because the source lacks it,
and a later run from the profile does not mark the added messages deleted either. Each account goes
into the history of the same account. The same source again changes nothing, unless this version takes more from a
source than the one that merged it. A source with a newer
schema than the copy takes the copy up to that schema, as an update of Viber does (the history before is
kept in `previous/`); later runs from the profile of the older Viber are translated up to the copy. A source is another backup copy, a profile copy (its caches are
decrypted with its `machine-id` file or `--machine-id`, apart from the caches of this machine) or a
plain decrypted file (with `--account PHONE`: whose history it is). An account of a source that this
profile does not have gets a history of its own, from the sources alone (`in_profile: false`); with
no Viber profile on the machine, `backup DIR --add SOURCE` adds the sources and says so on stderr. A message the source has deleted (for everyone, or marked in
its copy) keeps its content here, marked deleted in Viber with the earliest time it was noticed; a
message whose time in the source is more than a minute away keeps the time of this copy, with a line on
stderr; a message only the sources have takes the text of the one that edited it last; the reactions of a
source come only with the messages it brings; a contact both have keeps what this copy knows of it, and a
field this copy lacks (the name in the address book, the name the person gave in Viber, the phone) comes
from the source; the state of the files and the metadata Viber keeps about a message, a chat or a contact come
with those the source brings; a direct chat is the same chat when the sides know the person by different keys but
share its messages. The chats and contacts the profile does not have get ids below zero, and keep them
(`viberdb --backup DIR messages -72`). The files and thumbnails of messages that a source (a
backup copy, or a profile copy with its downloads) has and this one lacks are copied from it, also for
an account only the sources have (a file the machine lacks is then not missing); so are the avatars of
contacts and chats this copy lacks, by the id Viber downloaded the picture by.

## Bringing the history of a backup copy back into Viber

After Viber was installed anew it has only a part of the history, the backup copy has all of it.
`viberdb --backup DIR restore -o FILE` makes a database for Viber: that of the profile, every row of it as it
is, and the messages, chats, contacts and reactions only the copy has. The profile and the copy are not
changed; you put FILE in place yourself.

```bash
viberdb --backup /backup/viber restore --dry-run            # what would be added and what is left out
viberdb --backup /backup/viber restore -o for-viber.db      # quit Viber first
```

1. Look at the counts of `--dry-run`.
2. Quit Viber (from the tray icon) and run the command with `-o`: what Viber writes later is not in the file.
3. Do what it prints: a safe copy of `viber.db`, `viber.db-wal` and `viber.db-shm` of the account, then the file
   in their place as `viber.db`. To go back, put the safe copy back.

* Left out: the messages you deleted in Viber (`--with-deleted` takes them), those deleted for everyone, and the
  posts of communities and channels Viber has (it loads them itself).
* `--chat CHAT` (repeatable), `--since`, `--until` - only a part of the copy.
* Viber may keep one person as two contacts, by the phone and by the Viber id, with a chat each. `restore` prints
  such pairs; `--join-chats` joins those the copy proves to be one person. The same name alone is no proof: such
  pairs are only printed.
* What was added is read and is not sent again. The history comes back on this computer only, Viber does not pass
  it to the phone.
* The files of messages are not in the database: `missing_files` counts the added messages whose file is not on this
  computer.
* The copy may be of an older Viber than the profile, not of a newer one: update Viber first.
* Checked with Windows Viber 29.11 (2026-12-29): it took the file, showed the chats in order, sent a new message and
  sent nothing old again. Not checked in Viber 27.x and older: there keep the safe copy of step 3 with special care.
* Output: records with `what`, `count` (`messages`, `reactions`, `chats`, `contacts`, `left_deleted`,
  `left_deleted_everyone`, `left_community`, `unread`, `missing_files`) and for a pair of chats `joined`, `split` or
  `same_name` with `chats` and `name`.
