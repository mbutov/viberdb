# Feature Specification: A web interface to the history

**Feature Branch**: `022-web-interface`

**Created**: 2026-12-27

**Status**: In progress (2026-12-27): the core and safety rules, every User Story, the shortcuts and the Windows tray done; the live checks on Linux and macOS and the macOS application icon open

**Input**: The owner (2026-12-27), after the agent proposed a GUI for viberdb: "может сделать в виде веб-сервера?", then "начинай" on the proposal: `viberdb web` - a local web server in the same binary that opens the browser and shows the history: the state of the backup copy, the chats and the messages of a chat (deleted in Viber marked, edits, calls, files, reactions in place), a search over everything with the filters of `search`, export of a chat or a period; later tabs: calls, files, stats. Read only. Sources: the profile (live) or a backup copy. Safe by default: this machine only, a random port, a secret link, checks of the requests; the network only on an explicit request, with a password. Pages carried in the binary. A desktop window may wrap the same interface later.

## Clarifications

### Session 2026-12-27 (decisions of the agent, for the owner to review)

- Q: Who is the interface for? -> A: People who do not use a terminal (most downloads are for Windows) and the owner: to keep the history and to find things in it, deleted messages included. Not a Viber client: it sends nothing.
- Q: A local server or a desktop application? -> A: A local server in the same binary first (the owner's choice); the same pages may be wrapped into a desktop window later (out of scope here).
- Q: Export from the browser: where do the files go? -> A: The browser downloads one archive with the pages, files and JSON Lines that `export` writes; nothing is written next to the history on the serving machine.
- Q: Access from other devices (a phone, another computer at home)? -> A: In scope as the lowest priority: only with an explicit address to listen on and a password, with a warning; never by default.
- Q: Calls, files and stats tabs? -> A: Not in the first version; the first version is the backup state, the chats, the search and export.

### Session 2026-12-27 (the owner)

- The owner: "на сайте должны быть наши иконки и фавикон, версия закреплённая в хидере или футере, ссылка на сайт, предупреждение о новой версии (если она вышла), обновление прямо из веб-интерфейса" -> User Story 9, FR-021 - FR-023. The upgrade replaces the viberdb binary (not the history, not Viber's files); it is the one action of the interface that writes, by the owner's request.
- The owner (2026-12-27, answers to the agent's questions before the ideas of specs/ideas.md were built): the service serves the web interface only with `--web` (not by default); the interface stays in English and Russian for now; `install` always creates a shortcut that opens the archive; on Windows the tray icon appears by itself with the service and `--web`.
- Q (the owner): "нужны ли два веб-сервера одновременно?" -> A (proposed by the agent, accepted with "да"): one server per source: `viberdb web` for a source a running server of the same version already serves opens that server (FR-024); another source gets its own server, and the session cookie is per port so two servers keep their sessions. The chosen language is kept in a cookie shared by every port of `127.0.0.1` (no secret in it), so it outlives a server on a port the system gave.

### Session 2027-01-01 (the owner)

- The owner: "я хочу добавить ссылку на веб вайбердб в сохранённые в браузере. браузеры на рабочем и лаптопе синхронизируются. ссылка с секретом работает только на одном", and on copying the secret between the computers: "это однократное решение проблемы, а если она возникнет у кого-то ещё?" -> the browser keeps the session of the service, so the bookmark carries no secret (FR-034, accepted with "да").

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Read the history in the browser (Priority: P1)

The owner runs `viberdb web` (or double-clicks the program and chooses it); the browser opens on a page with the list of chats; a click on a chat shows its messages, newest at the bottom, older ones as the owner scrolls up.

**Why this priority**: the reason for the interface; without it nothing else is reachable.

**Independent Test**: a synthetic profile with a direct chat, a group and a community, with a deleted message, an edited one, a call, a photo with a thumbnail, a file, a reaction and a pin; `viberdb web --no-open` prints the address; a browser on that address shows the three chats and, in the direct chat, every one of those messages in its place.

**Acceptance Scenarios**:

1. **Given** a profile on the machine, **When** the owner runs `viberdb web`, **Then** the default browser opens on the interface within 3 seconds and stderr prints the address and how to stop the server.
2. **Given** the list of chats, **When** it is shown, **Then** each chat has its name, kind, avatar, the time and a short preview of the last message, newest chats first, and a field that filters the list by name or phone.
3. **Given** a chat, **When** the owner opens it, **Then** the messages are shown with author, time, text, quotes, reactions, edit marks, pins, calls (direction, outcome, duration), shared contacts, links with their previews, and files (images as thumbnails that open in full size; other files with name and size, opened or saved on click).
4. **Given** a message deleted in Viber that the backup copy kept, **When** it is shown, **Then** it has its content and a visible mark "deleted in Viber" with the time it was noticed; a message deleted for everyone without kept content shows that it was deleted.
5. **Given** a chat with tens of thousands of messages, **When** the owner scrolls up, **Then** older messages load in portions without the page freezing.
6. **Given** a file the history names but the disk does not have, **When** it is shown, **Then** the message says the file is missing instead of a broken image.
7. **Given** the interface, **When** the browser asks for Russian or English, **Then** the interface is in that language (Russian or English only; English otherwise); the owner can switch it.

---

### User Story 2 - Search everything (Priority: P1)

The owner types words in one search field and gets the matching messages of every chat, newest first; filters narrow the search; a click on a result opens the chat at that message.

**Why this priority**: finding a message is the most common reason to open an archive.

**Independent Test**: on the synthetic profile, the results of a query with each filter equal those of `viberdb search` with the same options (the same messages in the same order); a click on a result opens the chat scrolled to it with the message highlighted.

**Acceptance Scenarios**:

1. **Given** a query, **When** the owner searches, **Then** the results show chat, author, time and the text with the matched words highlighted, as many as `search` gives with its default limit, with a way to load more.
2. **Given** the filters of `search` (chat, kind of chat, author, period, type of message, deleted only, whole words, any form of the words, typos, a regular expression), **When** the owner sets them, **Then** the results are those of `search` with the same options.
3. **Given** a result, **When** the owner clicks it, **Then** the chat opens at that message, highlighted, with the messages around it, and scrolling works both ways from there.
4. **Given** a query with no matches or a wrong regular expression, **When** the owner searches, **Then** the page says so in words, without a technical error.

---

### User Story 3 - Only the owner can see it (Priority: P1)

The history is private: nobody else on the machine or on the network, and no web page open in the same browser, can read it through the server.

**Why this priority**: a server with the history open to other programs or pages would be worse than no interface (constitution, principle II).

**Independent Test**: with the server running, requests without the secret, with a wrong `Host` or with a foreign `Origin`, from another machine, and a page of another origin in the same browser all get nothing of the history; the request with the secret link gets in once and then works by its session.

**Acceptance Scenarios**:

1. **Given** `viberdb web` with no options, **When** it starts, **Then** it listens only on the loopback address of this machine, on a port the system chooses, and makes a new random secret for this run.
2. **Given** the link with the secret, **When** the browser opens it, **Then** the server gives the browser a session that only this server reads, and the address bar no longer shows the secret.
3. **Given** a request without the session or the secret, or with a wrong secret, **When** it comes, **Then** the server answers that access is refused and gives no data, not even the names of chats.
4. **Given** a request whose host name is not the address the server listens on, or a request sent by a page of another origin, **When** it comes, **Then** the server refuses it (this stops pages of other sites from reading the history through the browser).
5. **Given** a message text, a name or a file name with markup or script in it, **When** it is shown, **Then** it is shown as text and nothing in it runs (principle III: the history is data).
6. **Given** the interface, **When** it is open, **Then** the browser loads nothing from other sites: no fonts, scripts, images or link previews from the internet; a link in a message opens only on a click, in a new tab.
7. **Given** the server, **When** it runs, **Then** it writes nothing to the Viber profile or to the backup copy, and nothing to disk besides what other read commands write (the viberdb cache).
8. **Given** Ctrl+C or the end of the terminal session, **When** the server stops, **Then** the secret is no longer valid and the port is free.

---

### User Story 4 - New messages appear by themselves (Priority: P2)

While Viber runs, new messages, edits, reactions and deletions show up in the open chat and in the list of chats without reloading the page.

**Why this priority**: the interface replaces `watch` for people; the archive stays current without effort.

**Independent Test**: with the server on a synthetic profile, adding a message, an edit and a deletion to the database shows them in the open page within the time `watch` notices them; the list of chats moves the chat to the top.

**Acceptance Scenarios**:

1. **Given** an open chat and a running Viber, **When** a message comes, **Then** it appears at the bottom; if the owner has scrolled up, a notice offers to jump down instead of moving the view.
2. **Given** an edit or a deletion in Viber, **When** viberdb notices it, **Then** the message changes in place (deleted messages stay with their mark, as in `watch`).
3. **Given** a backup copy as the source, **When** the copy is updated (by the service or by hand), **Then** the page shows the new state without reloading.
4. **Given** no changes, **When** the server waits, **Then** it puts almost no load on the CPU and does not write to disk (principle VII).

---

### User Story 5 - Is my history safe? (Priority: P2)

The first screen tells the owner whether the backup copy is current: when it was updated, how many messages and deleted messages it keeps, whether the service is running; if there is no copy, it says how to start one.

**Why this priority**: keeping the history is the main reason people install viberdb; the interface must show it at a glance.

**Independent Test**: with a backup copy configured and the service off, the first screen shows the time of the last update, the counts of messages and of messages kept after a deletion in Viber, and that the service is not running, with the command that starts it.

**Acceptance Scenarios**:

1. **Given** a backup copy (the one of `--backup`, the service or the config), **When** the first screen opens, **Then** it shows per account: the time of the last update, messages, messages deleted in Viber that the copy keeps, files, and the result of the last check if there was one.
2. **Given** the backup service, **When** it runs or not, **Then** the screen says which; when it is not running or there is no copy, it shows the command that starts it (the interface does not install it itself in the first version).
3. **Given** a copy that has not been updated for more than a day while the profile has newer messages, **When** the first screen opens, **Then** it says the copy is behind.

---

### User Story 6 - Take a chat away (Priority: P2)

The owner chooses a chat (or several) and a period and gets an archive with the same pages, files and JSON Lines that `viberdb export` writes, to keep or to give to someone.

**Why this priority**: people ask to save a conversation, for themselves or as evidence; the command already exists.

**Independent Test**: exporting a chat for a period from the interface gives an archive whose contents equal the directory `viberdb export` writes for the same chat and period.

**Acceptance Scenarios**:

1. **Given** a chat and a period, **When** the owner asks for an export, **Then** the browser downloads one archive named after the chat and the period, with the pages that open in a browser without viberdb, the files and the JSON Lines.
2. **Given** a large export, **When** it is being made, **Then** the page shows that it is in progress and can be cancelled.
3. **Given** an export, **When** it is made, **Then** nothing is left on the serving machine after the download (no temporary files beyond the time of the download).

---

### User Story 7 - Look from another device at home (Priority: P3)

The owner keeps the backup on a home server or a desktop and wants to read it from a laptop or a phone in the same network.

**Why this priority**: useful but risky; only on an explicit request.

**Independent Test**: `viberdb web --listen 0.0.0.0:8080` without a password refuses to start; with a password it starts, prints a warning, and a browser of another machine gets in only after the password.

**Acceptance Scenarios**:

1. **Given** `--listen ADDRESS` that is not a loopback address, **When** no password is set, **Then** viberdb refuses to start and says how to set one.
2. **Given** a password, **When** the server starts on such an address, **Then** stderr warns that the history is reachable from the network, that the connection is not encrypted, and suggests a VPN or a tunnel for access from outside the home.
3. **Given** a browser of another machine, **When** it opens the address, **Then** it gets a login page; after the password, a session; repeated wrong passwords slow down the next tries.
4. **Given** the password, **When** it is set, **Then** it is not taken from the command line (where other users of the machine see it), but from the environment, a file or a prompt.

---

### User Story 8 - The service serves it too (Priority: P3)

The owner whose backup service runs all the time wants the interface always at hand, as a bookmark, without starting anything.

**Why this priority**: convenience on top of User Story 1.

**Independent Test**: `backup --follow --web` keeps the copy up to date and serves the interface of the copy; the address and the secret stay the same across restarts of the service, so a bookmark keeps working.

**Acceptance Scenarios**:

1. **Given** `backup DIR --follow --web` (and the service installed with it), **When** it runs, **Then** it serves the interface of the copy in DIR on a fixed loopback port with a secret kept in the private viberdb configuration.
2. **Given** that secret, **When** the owner asks for it (`viberdb web --link`), **Then** viberdb prints the link; a new secret can be made, which ends the old sessions.
3. **Given** a browser that opened the interface of the service once (the shortcut, `viberdb web`), **When** it is closed and opened again, **Then** the address without the secret (`http://127.0.0.1:8423/`) opens the history: a bookmark, the same one on every computer with the service, each with its own secret.
4. **Given** a browser without a session, **When** it opens that address, **Then** the page says how to get in, in English and Russian, with no data.

---

### User Story 9 - Which viberdb is this, and update it (Priority: P2)

The pages carry the icons of viberdb, show its version and a link to its site at all times; when a newer release is out, a notice says so and a button updates viberdb in place.

**Why this priority**: the owner's request; people who do not use a terminal update from the page or not at all.

**Independent Test**: with the update check having seen a newer release, the page shows the version, the notice and the button; the button asks for a confirmation, runs the upgrade, and the page comes back with the new version without a new link.

**Acceptance Scenarios**:

1. **Given** any page, **When** it is shown, **Then** the tab has the viberdb icon, the header has the logo (a link to the site) and the version (a link to the changes of the versions), both in the language of the page.
2. **Given** the update check saw a newer release (the same check and settings as the commands, spec 017), **When** the page is open, **Then** a notice names the new and the current version; a server running for days checks again when the check is due.
3. **Given** the notice, **When** the owner presses "Update" and confirms, **Then** viberdb downloads the release, checks its sha256 (as `viberdb upgrade`), replaces itself, starts the new version on the same port with the same secret, and the page reloads with the new version.
4. **Given** a viberdb from npm, **When** a newer release is out, **Then** the notice shows the npm command instead of the button.
5. **Given** a failed download or a wrong sum, **When** the owner updates, **Then** the page says so and the running version keeps serving.

---

### User Story 10 - Who is this person? (Priority: P2)

A click on the name of a direct chat, or on the author of a message in a group, opens the card of the person: the photo, and every avatar of them the backup copy kept (a new one is added when they change it, the old ones stay), the name in the address book and in Viber, the phone, the birthday, whether they are in the address book, their messages (how many, the first and the last), the calls with them, and the chats with them, each opening the chat. A click on the name of a group opens its members with their roles, the former ones on request, and its joins and leaves; a member opens their card.

**Why this priority**: the owner's request of 2026-12-28 ("profiles of other users"); the commands know all this (`contacts`, `members`, `stats`, `calls`, `chats --member`) but the pages showed only a name.

**Independent Test**: on a backup copy where a contact changed the avatar twice, the card shows the avatar now and two earlier ones with the times they were added and the facts of `contacts --id`; the members of a group are those of `members`, with `--all` and `--history` on request.

**Acceptance Scenarios**:

1. **Given** a direct chat, **When** the owner clicks its name, **Then** the card of the other person opens with the facts of `contacts`, `stats --from`, `calls --with --summary` and `chats --member`.
2. **Given** a backup copy (the source, or the copy of the config for a profile) with several avatars of the person, **When** the card is open, **Then** it shows the earlier ones (not the avatar now again, each picture once) newest first with the time each was added; a click on the large photo or on a kept one shows it in its own size (no more than the window) with its size in pixels and a link to the file, and the arrows step to the newer and the older ones; the members of a group show the avatars of the group the same way. When Viber has no file of the avatar now, the large photo is the last one the copy kept, says so with its time, and is not repeated among the earlier ones.
3. **Given** a group, **When** the owner clicks its name, **Then** its members open (`members`), with "also former" (`--all`) and "joins and leaves" (`--history`); a click on a member opens the card, and its "Back" returns to the members as they were left (the toggles, the scroll).
4. **Given** a message of a group, **When** the owner clicks its author, or a name of who reacted to a message, **Then** the card of that person opens.
5. **Given** a person outside the address book, **When** any page shows them, **Then** their phone is shown (the owner's choice of 2026-12-28: the pages read as `--phones`).

---

### User Story 12 - The address book (Priority: P2; the owner's request of 2026-12-29)

"Address book" over the list of chats opens the contacts: a search by a part of the name or the phone in any form, the people of the address book or everyone Viber knows, each opening the card; what is found downloads as vCard (with photos on request) or CSV. The card has the phone as a `tel:` link and the vCard of the person.

**Why this priority**: the owner's request; `contacts -o` could do it only from the command line.

**Independent Test**: the files of the page equal those of `contacts -o` with the same choice; a search shows the records of `contacts --grep`.

**Acceptance Scenarios**:

1. **Given** the address book open, **When** the owner types a part of a name or phone, **Then** the list and the files hold the people `contacts --grep` finds, of the address book only unless "everyone Viber knows" is on.
2. **Given** people without a phone in the list, **When** it is shown, **Then** the page says how many of them the vCard will not have.
3. **Given** the card of a person with a phone, **When** the owner clicks "Download the vCard", **Then** the browser gets the file of that person with the photo, also of one outside the address book.

---

### User Story 11 - Find it and start it (Priority: P1; the owner's request of 2026-12-28)

Someone who does not live in a terminal hears of viberdb, or upgrades from 0.11, and should find the history in the browser without reading the whole manual: the README and the top of the site show it with a picture and the way to start it; a double click on the downloaded viberdb.exe opens it; `install` and `upgrade` say where the shortcut is; an agent asked to show the history starts it and gives the link, and an MCP client without a terminal (Claude Desktop) opens it with a tool.

**Why this priority**: the web interface is the way for people who do not use a terminal, and nothing led them to it: the README did not name it, the section of the site was far down, a double click on the binary printed an error, the agents did not know it.

**Independent Test**: a double click on viberdb.exe opens the browser; `viberdb` with no command names `viberdb web`; `install` names the shortcut and `viberdb web`; the README and the top of the site show the web interface; the skill and the MCP tool `web` start it.

**Acceptance Scenarios**:

1. **Given** viberdb.exe downloaded on Windows, **When** it is started by a double click, **Then** the browser opens the history as the shortcut does (`web --idle 10`) and the console window goes.
2. **Given** a terminal (or a program), **When** `viberdb` runs with no command, **Then** it fails as before (exit 1) and its message names `viberdb web` first.
3. **Given** `install` or an `upgrade` of an installed viberdb, **When** it ends, **Then** it says how to open the history: the shortcut and `viberdb web`.
4. **Given** a viberdb with the web interface (upgraded, or new) that has not said so yet, **When** it first runs a command in a terminal, **Then** one line says that the history also opens in the browser (`viberdb web`); never again, never in a script.
5. **Given** the README or the home page of the site (en, ru), **When** read, **Then** the history in the browser is near the top with a picture of synthetic data and how to start it.
6. **Given** an agent with the skill, **When** the user asks to look through the history themselves, **Then** the agent starts `viberdb web` and gives the link; **Given** an MCP client, **When** it calls the tool `web`, **Then** the browser opens the history and the tool answers with the link.

### Edge Cases

- No Viber profile and no backup copy: the server does not start; stderr says what it looked for, as other commands do.
- Several accounts in the profile or the copy: the interface lets the owner choose the account; the default is the one other commands take.
- A profile that cannot be decrypted (another machine's copy without its machine id): the same error as other commands, before the server starts.
- The chosen port is taken: with `--port`, an error naming the port; without it, the system gives another one.
- The browser cannot be opened (no desktop, a server over ssh): the address is printed and the server keeps running.
- Two servers at once (two terminals): each has its own port and secret; both read the same cache safely, as two commands do.
- A very long message, a chat with thousands of members, a file name with path separators: shown without breaking the page; a file is served only if the history names it and it lies where the `attachments` rules find it (no other file of the disk can be requested).
- Viber changes the schema or removes a file while the page is open: the page shows the error of that request and keeps working.
- The session of a browser outlives the server: after a restart without `--web` of the service, the old link is refused and the page says to open the new one.
- A screen reader or the keyboard only: the list, the chat and the search can be used without a mouse.
- A phone screen: the list and the chat are shown one at a time.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `viberdb web` MUST start a web server for the history of the source the global options choose (the profile by default, `--backup DIR`, `--plain FILE`), print its address on stderr, open the default browser on it (unless `--no-open`), and serve until stopped (Ctrl+C, the end of the session, or a signal); exit code 0 on a normal stop, 1 when it cannot start.
- **FR-002**: The server MUST listen by default only on the loopback address of the machine, on a port the system chooses; `--port N` MUST choose the port; `--listen ADDRESS:PORT` MUST choose another address (User Story 7).
- **FR-003**: Every run MUST make a new random secret of at least 128 bits; the link the browser opens MUST carry it; the first request with it MUST give the browser a session readable only by the server (not by scripts of the page) and sent only to this server, and redirect to an address without the secret.
- **FR-004**: The server MUST refuse every request without a valid session or secret, with a wrong `Host` (not the address it listens on), or sent by a page of another origin; refused requests MUST get no data of the history. Responses MUST forbid embedding the pages in frames of other sites and loading scripts or styles from anywhere but the server itself.
- **FR-005**: The server MUST only read: it MUST NOT write to the Viber profile or the backup copy, MUST NOT change Viber data in any way, and MUST write to disk only what other read commands write (the viberdb cache); export (FR-013) MUST stream the archive to the browser.
- **FR-006**: The interface MUST show the list of chats with name, kind, avatar, the time and a preview of the last message, newest first, as `chats` gives them, with a filter by name or phone; hidden and archived chats as `chats --all` does, on request.
- **FR-007**: The interface MUST show the messages of a chat with every field the records of `messages` have (author, time, text, quote, reactions, edits, pins, calls, files, links, shared contacts, deletion marks), loading older messages in portions as the owner scrolls.
- **FR-008**: Files and avatars MUST be served on request, only those the history names and the `attachments` rules find (downloads, thumbnails, the files of a backup copy); images MUST show as thumbnails that open in full size; a missing file MUST be shown as missing.
- **FR-009**: The search MUST give the same results, in the same order, as `search` with the same text and options (chat, kind, author, period, types, deleted, whole words, forms, typos, regular expression, limit); a result MUST open its chat at that message with the messages around it.
- **FR-010**: With the profile as the source, the open page MUST receive new messages, edits, reactions and deletions as `watch` notices them, without reloading; with a backup copy, the new state after the copy changes; waiting MUST NOT load the CPU or write to disk.
- **FR-011**: The first screen MUST show the state of the backup copy as `info --backup` and `backup --check` report it (per account: last update, messages, kept deleted messages, files, the last check), whether the backup service runs, and how to start it when it does not.
- **FR-012**: The interface MUST be in English and Russian, chosen by the language the browser asks for and switchable; it MUST work without the internet and load nothing from other sites.
- **FR-013**: Export MUST give the browser one archive with what `export` writes for the same chats, period and options (pages, files, JSON Lines), made as it is downloaded, cancellable, leaving nothing on the serving machine.
- **FR-014**: Message texts, names, file names and link titles MUST be shown as text: no markup or script from the history may run in the page; links in messages MUST open only on a click, in a new tab, without telling the target which page they came from; link previews MUST NOT be fetched from the internet.
- **FR-015**: The data the pages get from the server MUST be the JSON records of the commands (`chats`, `messages`, `search`, `info`, `attachments`) with the same fields; a record field the interface needs that the commands do not have is added to the command's records too (constitution, principle V: stable fields).
- **FR-016**: Listening on a non-loopback address MUST require a password given by the environment, a file or a prompt (not by an argument); without it viberdb MUST refuse to start; with it, stderr MUST warn that the history is reachable from the network unencrypted; the login MUST slow down after wrong passwords.
- **FR-017**: `backup --follow --web` MUST serve the interface of the copy it keeps on a fixed loopback port with a secret kept in the private viberdb configuration; `viberdb web --link` MUST print that link; `viberdb web --new-secret` MUST replace the secret, ending the sessions made with the old one; `install --service` MUST pass `--web` on when given it.
- **FR-018**: The pages, styles and scripts MUST be carried in the binary (principle IV): the program stays one file, works without installation, and needs nothing else at run time.
- **FR-019**: The pages MUST work in the current versions of Chrome, Edge, Firefox and Safari, on a desktop and on a phone screen, and with the keyboard alone.
- **FR-020**: The user and agent documentation (en, ru), `llms.txt`, `AGENTS.md` and `changes.md` MUST describe `web`, its options and its safety rules; the agent documentation MUST say that an agent starts the server only when the owner asks.

- **FR-021**: Every page MUST carry the icons of the site (favicon, logo) from the binary, and show the version of viberdb and a link to its site; the version links to the page of the changes.
- **FR-022**: When the update check (spec 017) saw a newer release and the check is on, the page MUST say so; `POST /api/upgrade` MUST run `viberdb upgrade` (sha256-checked) and, when the binary changed, start the new binary on the same port with the same secret, keeping the sessions; a viberdb from npm MUST show the npm command instead. This is the only writing action of the interface (FR-005 otherwise holds).
- **FR-024**: `viberdb web` for a source that a running server of the same version already serves (the same profile, account, copy or file, and `--port` if given) MUST open that server's link (printed on stderr, the browser opened) and exit 0 instead of starting a second server; the record of a running server (port, secret, pid) lives in the private cache and goes with the server. The session cookie MUST be named per port.
- **FR-025**: `install` MUST put a shortcut named viberdb where the system lists programs (Linux: a desktop entry in the applications directory of `XDG_DATA_HOME`, with the icon of the site; macOS: `~/Applications/viberdb.app`; Windows: a Start menu link with the icon of viberdb.exe) that runs `viberdb web --idle 10`; `uninstall` MUST remove it; a system that refuses it is a note, not an error. `web --idle MINUTES` MUST stop a server after so many minutes with no request (none in flight) and, on Windows, drop its console window.
- **FR-026**: On Windows, `backup --follow` serving the web interface MUST show an icon in the tray (the icon of viberdb.exe, a tooltip): a click opens the archive (the kept link); its menu opens the archive or stops the backup (the process ends as on Ctrl+C); the icon goes when the process ends. Russian texts when Windows speaks Russian, English otherwise.
- **FR-027**: A click on the name of a direct chat or on the author of a message in a group MUST open the card of the person (User Story 10) from the records of `contacts --id`, `stats --from`, `calls --with --summary` and `chats --member`, and the avatars the backup copy kept of them (`GET /api/avatars/contact/<id>`, each served by `/avatar/contact/<id>?n=N`; the copy is the source when it is one, else the copy of the config). A click on the name of a group MUST open its members (`members`, `--all`, `--history`) with the avatars of the group (`/api/avatars/chat/<id>`). Where the profile has no avatar, the last one the copy of the config kept MUST be shown instead, and the card MUST say that it is the last one saved. Every avatar of a card or of the members MUST be viewable in its own size, as the file is.
- **FR-028**: The pages MUST show every phone, also of people outside the address book: the server reads as `--phones` does (the owner's choice of 2026-12-28).
- **FR-029**: `viberdb` with no command MUST, on Windows when its console window is its own (a double click), do what the shortcut does (`web --idle 10`); otherwise it MUST fail as before (exit 1) with `viberdb web` named first in its message. On Linux and macOS it MUST NOT start a server for want of a terminal: programs (agents) run it so too (User Story 11).
- **FR-030**: `install`, and `upgrade` of an installed viberdb, MUST end with how to open the history (the shortcut, `viberdb web`). The first command (not `install`, `upgrade`, `uninstall`, `docs`) run with stderr on a terminal MUST say once, in one line, that the history also opens in the browser; `install` and `upgrade` saying it count. The mark is `<cache>/web-told`, a file of its own (the update check rewrites `update.json` with what it read before its request); `uninstall` removes it with the cache.
- **FR-031**: The README (en, ru) and the top of the home page of the site (en, ru) MUST show the web interface with a picture of synthetic data and how to start it (the download, the double click or `viberdb web`, the shortcut of `install`).
- **FR-032**: The skill and `llms.txt` MUST tell an agent to start `viberdb web` and give the link when the user wants to look through the history themselves; the MCP server MUST have a tool `web` that starts the server of the source (or finds the running one), opens the browser unless asked not to, and answers with the link.
- **FR-033**: The pages MUST show the address book (User Story 12) from the records of `contacts`, and MUST give what is shown as the vCard or CSV file `contacts -o` writes with the same choice; the card of a person MUST have the phone as a `tel:` link and the vCard of the person.
- **FR-034**: The session of the service's server (its secret is a kept one) MUST outlive the browser: 400 days from the last opening of the page, the longest browsers allow; that of any other server MUST end with the browser. A browser without a session MUST get at `/` (403) a page that says how to get in, in both languages, with no data; a wrong key or a used code with a valid session MUST open the page. `--new-secret` MUST end the lasting sessions too.
- **FR-023**: The open chat, a search and the address book MUST have addresses (`#chat=ID`, `#search=TEXT`, `#contacts`) that open them again (a bookmark, a reload); the filters of a search follow its text (`&from=NAME&forms=1`), so "Back" returns to the search as it was.

### Key Entities

- **Server run**: one `viberdb web` (or a service with `--web`): the source, the address, the secret, the sessions given by it.
- **Session**: what a browser got for the secret or the password; valid while the server runs and the secret is the same.
- **Secret**: random, per run (or kept for the service); the only way into a session besides the password of User Story 7.
- **Page data**: the JSON records of the existing commands; the interface adds no data of its own, except the list of the avatars a backup copy kept (when each was added), read from its manifest.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: On the owner's real history (about 180 000 messages, 400 chats), the list of chats appears within 2 seconds of opening the link, and a chat of 20 000 messages shows its newest messages within 1 second.
- **SC-002**: A search shows its first results no later than `viberdb search` with the same options gives them, plus 0.5 seconds.
- **SC-003**: Every request without the session or the secret, with a wrong host or a foreign origin gets no data: 100% in the tests of each kind.
- **SC-004**: With the interface open for an hour, the browser makes no request to any address but the server's.
- **SC-005**: For each filter of `search` and for export, the interface gives the same messages and the same archive contents as the command with the same options (checked by tests on the synthetic history).
- **SC-006**: A new message appears on the open page no later than `watch` prints it.
- **SC-007**: A person who never used viberdb finds a message by a word and opens it in its chat in under a minute on first use.
- **SC-008**: The release binary grows by no more than 1 MB.

## Assumptions

- The interface is a local server in the viberdb binary; a desktop window around it, installers and the signing of an application are out of scope (issue #154 stays as it is).
- Calls, files (a gallery), stats, `diff`, `forget`, adding sources and the chat filter of the backup are not in the first version; they may come later as tabs over the same server.
- The interface does not install or remove the backup service; it shows the command (User Story 5).
- "Deleted in Viber" and the other marks mean what they mean in the records of the commands; the interface invents no new marks.
- The constitution allows the network only to check for and download a new version (principle II); a server for the owner's browser on the loopback address is not a use of the network in that sense, and listening on the network (User Story 7) is a use the owner asks for explicitly; the plan proposes the wording of that amendment.
- Viber is not needed for a backup copy as the source; for the profile as the source, live updates follow the rules of `watch`.
