# Ideas

Ideas discussed with the owner that are not specified yet. Each becomes a task of a spec or a spec of its own
before any code. Newest first.

## 2026-12-29: a history of a copy back into Viber

Asked by the owner after their old histories were merged into the live profile by hand (scripts, 2026-12-29).
Specified in [spec 023](023-restore-into-viber/spec.md), which waits for the owner's approval.

A command, for example `viberdb --backup DIR restore -o viber.db --profile PROFILE`, makes of a copy a plain
`viber.db` that Viber takes in place of its own. viberdb never writes into a Viber profile (the constitution), so
it only prepares the file, and the owner quits Viber and puts it in place, as in "Moving the history into another
Viber" of the documentation. What the file needs:

- The database of the profile as the base, not the copy: its schema with the triggers, its settings, unread marks and
  pending uploads; only what the profile lacks comes from the copy. Then no message of Viber can be lost.
- Positive ids for what is added: Viber gives ids with AUTOINCREMENT and sorts messages by `SortOrder`, which must be
  set to match the time.
- No tables of viberdb; the messages the owner deleted in Viber stay out unless asked for.
- One-to-one chats of the same person joined: a person known by the phone on one side and by the Viber id on the other
  gave 10 split chats in the merge by hand.
- The same schema on both sides, or the copy older than the profile: an older Viber does not open a newer schema.
- Checks before the file is given: integrity, foreign keys, no message of the profile missing, a report with counts.

To check live: Viber of each schema family (69, 83-86) starts with such a file, shows the messages in order, and new
messages of the joined people land in the one chat.

## 2026-12-27: the web interface of spec 022 and the desktop

Implemented in spec 022 on 2026-12-27 (with the owner's decisions: the web interface of the service only with
`--web`, English and Russian only, a shortcut on every install, the Windows tray with the service and `--web`):
the service serving the web interface, the shortcuts, the Windows tray. Still ideas: the macOS menu bar, a Linux
tray, more languages.

### The backup service serves the web interface (raise spec 022 User Story 8)

For most people this is the main way to use the interface: the service runs all the time anyway, so the
archive is always at hand as a bookmark, without starting anything.

- `viberdb install --service --web` installs a service that keeps the copy up to date and serves its
  interface: a fixed port and a secret kept in the private configuration, so the bookmark works across reboots
  and restarts of the service. Not on by default: only with `--web` or a question at install.
- `viberdb web --link` prints the address; `viberdb web --new-secret` replaces the secret if the link leaked.
- `viberdb web` with no source option opens the service's server when it runs: the copy is better than the live
  profile for people (it keeps deleted messages and is at most a minute behind Viber).
- Goes together with User Story 4 (the page follows when the service writes) and User Story 5 (the first screen
  shows that the copy is fresh and the service runs).
- Risk: a server on this machine runs all the time, not only while a terminal is open; the protection is the
  same (loopback, the secret, the request checks), the secret lives long, hence `--new-secret`.
- Windows: the service is a Task Scheduler task at logon (`schtasks`, the user's session, least privilege,
  hidden, restarted on failure, no console window; checked live 2026-12-24), so the server lives from logon to
  logoff. A loopback address raises no firewall prompt (only `--listen` would). Another user logged in on the
  same machine can reach 127.0.0.1 but gets nothing without the secret, which lives in the owner's private
  configuration. The upgrade from the page restarts the binary in place; the task keeps the process as its own.
  To check live with User Story 8.

### Shortcuts on all three systems

`install` puts a "viberdb" shortcut: the Start menu on Windows, a `.desktop` file on Linux, Applications on
macOS. It runs `viberdb web`, which opens the running server of the service (one server per source, FR-024).
For most people this is "the icon that opens the archive", with no tray process. Cheap; after User Story 8.

### A tray icon on Windows (`install --service --web --tray`)

- `Shell_NotifyIcon` and a hidden message window from `windows-sys` (already a dependency; a few more features),
  the icon of `assets/viberdb.ico` already carried in `viberdb.exe`; a thread of the `backup --follow` process
  of the task, which runs in the user's session.
- Menu: "Open the archive" (the browser on the service's interface), the state ("the copy was updated 2 min
  ago"), "Update viberdb" when a newer release is out, "Stop".
- About 300-400 lines; most downloads are for Windows. Optional, after User Story 8 (the menu needs the fixed
  address).

### A menu bar icon on macOS: deferred

`NSStatusItem` needs Cocoa through the Objective-C runtime: new crates (`objc2`, `objc2-app-kit`, against
principle X) or a lot of unsafe FFI by hand; the LaunchAgent would have to become interactive; without signing
(#154) macOS treats such a process with suspicion. Decide together with signing, when someone asks.

### A tray icon on Linux: not planned

There is no single tray: StatusNotifierItem over D-Bus (KDE and some others; a D-Bus library or the protocol by
hand), GNOME only with an extension, i3 only the old XEmbed protocol over X11. Three implementations for a small
share of users.

### More languages of the interface

The pages are in English and Russian (`src/web/assets/i18n.js`, one table of texts); another language, for
example Ukrainian, is a column of that table and the switch.
