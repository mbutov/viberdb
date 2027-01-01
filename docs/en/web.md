---
title: "Viber history in the browser: the web interface of viberdb"
description: "Read the Viber Desktop history in the browser: chats, search, deleted messages, address book, export. The server runs on your computer; from a phone at home with a password."
---

# Web interface

![The web interface of viberdb: the chats on the left, a family group with a photo and a message deleted in Viber on the right (made-up data)](assets/web.png)

`viberdb web` opens the history in the browser: the list of chats, the messages of a chat with their files,
quotes, reactions, calls and the messages deleted in Viber, and a search over every chat with the filters of
`search`. The server runs on this computer and only reads; Ctrl+C stops it.

## Start

```bash
viberdb web                          # the profile; the browser opens by itself
viberdb --backup /backup/viber web   # a backup copy
viberdb web --no-open --port 8080    # print the link, do not open the browser
```

Without a terminal: on Windows double-click `viberdb.exe`; on any system open the "viberdb" shortcut that
`viberdb install` puts into the menu of programs.

- `viberdb web` for a source that is already open in another `viberdb web` opens that one instead of
  starting a second server; another source gets a server of its own. With no source option, the server of
  the backup service (`--web` of [the service](backup.md#the-copy-all-the-time-the-service)) is the one when it runs.
- `--idle MINUTES` stops the server after so many minutes without requests (an open page keeps asking), as
  the shortcut of `install` does with 10.
- The header shows the version and links to this site; when a newer version is out, the "Update" button
  updates viberdb (sha256-checked, as `viberdb upgrade`) and the page comes back with the new version.

## Safety

- The link printed on stderr carries a secret made for this run; the browser keeps a session for it.
  Without it, from another site, or from another computer, the server gives nothing. The session ends with the
  browser; that of [the backup service](#with-the-backup-service) stays for 400 days after the last visit.
  The browser itself is opened with a link that works once (other users of the computer see the command line of
  the browser).
- The server listens only on this computer, on a port the system gives (`--port` chooses one).
- The pages load nothing from the internet; links in messages open only on a click.
- The pages show every phone, also of people outside your address book (as `--phones`).

## What the pages show

- With a profile, new messages, edits, reactions and deletions appear on the open page by themselves; with a
  backup copy, what the next update of the copy brings. The first screen shows the copy: when it was
  updated, its messages, the messages deleted in Viber it keeps, its files, and whether the service runs.
- A click on the name of a direct chat, or on an author in a group, opens the card of the person: the photo
  and the earlier avatars the backup copy kept of them (every new one is added, the old ones stay; a click on the
  big photo or a kept one shows it in full size, the arrows step through them), the names, the
  phone, the birthday, their messages, the calls, the chats with them. A click on the name of a group opens
  its members with their roles, also the former ones, and its joins and leaves, and the avatars of the group;
  "Back" in the card of a member returns to the members. A name under a message (who reacted) opens their
  card too. The phone of the card is a link for the program that makes calls; "Download the vCard" gives the
  contact with the photo as a file for another address book.
- "Address book" over the list of chats shows the people of your address book, or everyone Viber knows, with a
  search by a name or a phone; "Download vCard" and "Download CSV" give the people found, as
  [`contacts -o`](usage.md#address-book) writes them.
- `#chat=ID`, `#search=TEXT` and `#contacts` in the address open a chat, a search or the address book, in a page
  already open too. The filters of a search follow its text: `#search=TEXT&from=NAME&forms=1`.

![The card of a person in the web interface (made-up data)](assets/web-card.png)

![The address book in the web interface: the search, the vCard and CSV files (made-up data)](assets/web-contacts.png)

## Export

The "Export" button of a chat downloads an archive of what `viberdb export` writes for it (pages, files,
JSON Lines), for a period or the messages deleted in Viber only; nothing stays on the computer after the
download. A line under the header shows how far the export is, with a button that cancels it, or why it failed. "Export several chats" over the list of chats puts ticks on the chats: the ticked ones go into
one archive.

![The export of several chats: the ticked chats, the period, the archive (made-up data)](assets/web-several.png)

## From another device

`--listen ADDRESS:PORT` (for example `0.0.0.0:8080`) opens the history to other devices of the network, a
phone or another computer at home: it needs a password, from `VIBERDB_WEB_PASSWORD` or the first line of
`--password-file FILE` (never an argument: other users of the computer see arguments). A browser of another
device gets a login page; after a wrong password no password is checked for 1, 2, 4 ... 30 seconds. Open
the server by the IP address of the computer or by its name (`pc` or `pc.local`): other names are refused,
so that a page of another site cannot reach the server through its own name. The connection is not
encrypted: from outside the home use a VPN or an ssh tunnel, not an open port.

## With the backup service

The [backup service](backup.md#the-copy-all-the-time-the-service) can serve the web interface of its copy all the time, on a constant port
at an address that is a bookmark:

```bash
viberdb install --service backup /backup/viber --web
viberdb web          # open it: the browser gets access and keeps it
```

- The bookmark is the address of the open page, <http://127.0.0.1:8423/>, without a secret. The browser keeps its
  access for 400 days after the last visit, also when it is closed and when the computer restarts.
- One bookmark serves several computers, also when the browser syncs bookmarks between them: each one shows its own
  copy. On each, install the service with the same port and open viberdb once from the list of programs (or with
  `viberdb web`); the access itself is not synced. Until then the page says how to get in.
- `viberdb web --link` prints a link with the secret, for another browser of this computer; whoever has the link and
  the computer reads the history. `viberdb web --new-secret` replaces the secret and ends the access of every browser.
