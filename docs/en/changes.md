# History of versions

Releases: <https://github.com/mbutov/viberdb/releases>. Numbers in parentheses are pull requests and
issues of [the repository](https://github.com/mbutov/viberdb).

## 0.15.0 (not released yet)

* The browser keeps its access to the web interface of the backup service for 400 days after the last visit, not until it
  is closed. So the address without the secret, <http://127.0.0.1:8423/>, is a bookmark, and one bookmark serves every
  computer with the service, also where the browser syncs bookmarks: open viberdb there once from the list of programs.
  `viberdb web --new-secret` still ends every access.
* A browser without access gets a page that says how to get it, not only "access refused". A bookmark with the secret of
  another computer works too once the browser has access.

## 0.14.4

* A backup copy that got a newer database schema than the profile (a history of a newer Viber added with
  `backup --add`) is fast again: its messages had lost their indexes, and the list of chats in the web interface took
  up to a minute. A copy made before gets them back with its first update.

## 0.14.3

* `forget` also takes the text of a forgotten message out of the replies that quote it and the pins of it, in the
  copy and in an export; it names what it could not clean (a database of an unknown schema kept aside, a file it may
  not delete) and ends with code 1 then; an interrupted run is finished by the next one; it is many times faster on a
  large history.
* `backup --check --repair` removes no extra database while the history of the copy is missing or damaged.
* `export --force` into a directory of yours leaves the `*.part` files there that are not its own; a damaged
  `messages.jsonl` stops the export instead of starting it anew; a deleted call keeps its fields.
* On a Viber newer than viberdb knows, the backup service keeps one database a day aside, for 7 days, not one per change.
* A `config.toml` that cannot be read stops `backup`, `export` and `forget --excluded`: with the defaults the copy would
  take the chats you excluded. Lists over several lines and strings in single quotes are read now (#333).
* A damaged or empty history of the copy is noticed also when nothing changed in Viber; `backup --force` goes on also
  when nothing of it can be read, and keeps the damaged file next to the new one.
* One file that cannot be read does not stop `backup`: the rest is copied, the file is named, the exit code is 1.
* The backup service does not miss a change when Viber was writing during an update.
* No command writes into the profile Viber uses, also with another `--profile`, `--backup` or `--plain`.
* TSV: every row has the columns of the header, and the header does not depend on the first row (#334). `messages`,
  `search`, `calls`, `links`, `attachments`, `diff`, `events` and `watch` have new columns at the end, empty where a
  record has no such field: `edit_of`, `deleted_in_viber`, `deleted_for` and the fields of calls.
* Two direct chats of one phone are both named instead of "no chat matches"; `diff --chat` says when no source has the
  chat; a message without a time does not make `diff` find deletions.
* `links` and `attachments` with `--summary --by from` keep people of one name apart (`sender_id`); a person without a
  name is shown by the phone or as `contact N`; `stats --by chat,month` puts the chats in the order of their totals.
* `calls --missed --until` shows a call back after the period; `--since` takes both hours when the clocks go back;
  `search --context` shows a match that has no chat; `search` refuses a text that would match everything.
* `sql` keeps columns of one name (`a`, `a:1`) and takes a query that begins with a comment.
* The MCP server passes every integer above 2^53 as a string and goes on after a line that is not UTF-8.
* Reading a database of a newer schema than viberdb knows says so on stderr.
* The web interface: scrolling up in a long chat no longer jumps when older messages load, a chat that ends with a
  photo opens at its end, and pictures that load late do not move what you read (#335).
* With a backup copy an update leaves the list of chats and the focus where they were, and tells of the new messages
  below.
* The filters of a search stay on "Back" and for a new text; they are in the address (`#search=TEXT&from=NAME`). The
  forms of the words and the words with typos are marked too.
* `viberdb web --plain FILE` or `--profile DIR` with a relative path no longer opens the page of a server that shows
  another file of that name.
* The web server goes on after an error of a connection, and does not keep one for a page that is closed.
* A missing file says so when it is opened; calls show their time as `M:SS`; photos open from the keyboard; the
  calendar and long names fit a phone; after the password the page opens the chat of the address.

## 0.14.2

* The documentation is split into pages: installation, usage, web interface, backup copy, profiles, agents;
  `viberdb docs --full` and `docs --section` have them all.
* The table of commands names `forget` and `restore` too.

## 0.14.1

* The web interface in Russian: for whom a message was deleted in Viber ("for me", "for everyone") is in Russian too.
* The documentation has new pictures of the web interface, the address book among them.

## 0.14.0

* `viberdb --backup DIR restore -o FILE` makes a database for Viber of the profile and of what only the backup copy
  has: the history comes back into a Viber installed anew. `--dry-run` prints the counts; `--with-deleted`, `--chat`,
  `--since`, `--until`; `--join-chats` joins the two chats of one person. viberdb does not change the Viber profile:
  it prints how to put the file in place and how to go back.

## 0.13.3

* The web interface over a backup copy (`web --backup`, the service with `--web`): an edit, a mark of a deletion and a
  reaction taken back show in the open chat by themselves, as they do over a profile; before, the chat had to be
  opened again.
* `backup`, also `--follow` and the service: an update no longer writes temporary files (74 MB each time on a history
  of 180 000 messages) and takes a third less of the processor. The first update after the upgrade looks at the whole
  history once.
* The web interface: "Cancel the export" stops an export that is being prepared or downloaded.
* The web interface: `#chat=ID`, `#search=TEXT` and `#contacts` work when the address changes in an open page, not
  only when the page loads.
* The web interface: a chat with more than 1000 reactions in a row scrolls past them, and thousands of reactions to
  one message show at once instead of slowing the page down.
* `backup --add` of a source added before 0.13.2 gives the messages it brought the state of their files and their
  metadata, also when the source has not changed since; messages the profile has stay as the profile has them. The
  metadata of a contact both have come from the source too.
* `forget` refuses an option without a value (`--since ""` from a script with an unset variable chose every message)
  and a chat that neither the copy nor the export has, or a name of several chats: before, it did nothing and said
  nothing. `forget --export --chat` takes the chat named, by the rules of the other commands, and not every chat with
  that text in its name.
* `forget --account PHONE`: only this account of the copy. A `--chat` that several accounts of the copy have is an
  error that names them: before, the chat with that id left every account, though it is another chat in each.
* `backup` and `info --backup` count messages as `stats` and `chats` do: an edit is not a message of its own. The
  number in the copy goes down once by the number of edits; nothing leaves the copy.
* `backup` stops when the history of the copy is missing or damaged, instead of starting a new one without the messages
  deleted in Viber; `--force` goes on. A history changed by another program is taken with a line on stderr.
* `events`, `watch` and the web interface no longer miss a deletion next to a message whose metadata is empty.
* `keep_own_deletions = "none"` and `forget_own_deletions_in` are carried out at the next run, also when Viber wrote
  nothing since the last one.
* The web interface: a video plays and seeks also when its index is at the end of the file, and one without a thumbnail
  opens in a player instead of "The file is not on this computer".
* The web interface: "Back" of the browser returns to the chat, search or list shown before instead of leaving the page.
* The web interface: the day chosen in "until" of a search or an export is included. `--until` of the commands is not
  included, as before; the help says so.
* The web interface: a search says when it shows only a part of what it found; a late answer does not replace a newer
  one; the filter of the chats finds "ё" by "е" and a phone in its local form; the language changes in the open chat
  too; long names of chats no longer make the list scroll sideways; the card of a person without common chats has no
  "null".
* `links`, the web interface and the export end an address before the punctuation after it, and keep a closing bracket
  that belongs to it.
* `stats`: a message Viber recorded without a time no longer makes the periods begin in 1970; its period is empty.
* The text output shows control characters of messages as U+FFFD, so a message cannot change the terminal.
* `members --role` fails on an unknown role; `export` takes a chat named twice once; a line break in a name is a space.

## 0.13.2

* `backup`: a message, chat or contact the profile does not have (taken from another source with `--add`, or kept
  after it was deleted in Viber) keeps what Viber stores beside it: the state of its files and its metadata. What
  a copy lost before does not come back by itself.
* `forget` removes these rows of a message too.
* A profile whose `config.db` has no record of the account opens: the database is found by the directory with the
  phone number, and the key is given with `--key` (or `--user` for an old Viber). Without it the error says what is
  missing; it was "no account with viber.db".
* The documentation warns that a history of a backup copy must not be put into Viber.

## 0.13.1

* `backup --add` (Viber 27 and older): a reaction taken from another source keeps its link to the message. The
  commands showed such reactions, but Viber did not when the history was put back into it, and they were lost
  when the copy went up to the database of Viber 29. The next update of a copy
  that finds something new repairs the links.

## 0.13.0

* The web interface has the address book ("Address book" over the list of chats): a search by a name or a phone,
  the people of the address book or everyone Viber knows, and a download of what is found as vCard (with photos
  on request) or CSV, the same files `contacts -o` writes.
* The card of a person: the phone is a `tel:` link, "Download the vCard" gives the contact with the photo, and the
  avatar now is no longer shown a second time among those of the backup copy: only the earlier ones are, each
  picture once. `backup` does not keep the same picture again when Viber downloads it again.
* The web interface shows the last avatar of the backup copy where Viber has no file of it any more (letters were
  shown before); the card says that it is the last one saved, and when.
* `contacts --id ID -o FILE --all-known` writes the owner too when the choice is them alone.

## 0.12.2

* The browser keeps the avatars of the web interface for 10 minutes instead of loading them again each time
  they are shown; a new avatar may appear that much later. Everything else is still not kept, and with
  `--listen` neither are the avatars.
* The open chat of the web interface: an edit changes the message in place instead of adding one at the end; a
  message that comes while older ones are shown leaves no gap before it; more than a hundred reactions in a
  row, or messages of the same time, no longer end the paging; "No messages in this chat" goes away with the
  first message; more than a hundred new messages of a backup copy are all loaded; a chat opened while a
  found message was loading does not get messages of the other chat (#301).
* `backup DIR` and the backup service write only the changed part of the history into the copy, not the whole
  history: about 200 KB instead of 96 MB per update on a history of 175 000 messages. Changes of Viber that no
  command shows (counters of comments, contacts of strangers) do not write anything (#288).
* The export of the web interface shows how far it is (the chat, the messages, the files, then the download),
  and why it failed, on the page itself instead of an error page. The files of the messages go into the
  archive from where they are, without a second copy on the disk; closing the tab stops an export that is
  being prepared (#283).

## 0.12.1

* The browser is opened with a link that works once (other users of the computer see the command line of the
  browser), not with the secret of the server; `viberdb web` checks that a server is running by a keyed hash
  of a nonce, so the secret never goes to another program holding the port (#282, #294).
* `viberdb web --listen`: the server answers only an IP address or a name of this computer (`pc`, `pc.local`),
  so that a page of another site cannot reach it through its own name; after a wrong password no password is
  checked for 1, 2, 4 ... 30 seconds, from any address, and the waiting tries no longer hold the connections
  of the server (#281, #293).
* A query nobody waits for stops: a cancelled MCP call, the end of the MCP session and a web call over 2
  minutes interrupt their SQLite query (a long `sql` kept a core busy before) (#283, #291).
* Several tabs of the web interface no longer take all the connections of the browser: one tab asks the
  server for new messages and tells the others (#297); a request over the limit of the server gets "busy",
  not a broken connection (#296); the list of chats does not load its pictures again on every key of the
  filter (#295).
* The web interface opens a chat without messages by its link and says that it is empty; the empty posts of
  communities read "empty community post" (#292).
* Two viberdb processes on the same cache no longer lose its lock: closing a second descriptor of the file
  dropped the lock of the process, so a sync of another process could change the cache under a running
  command (#280, #287).
* On Windows `install` adds `%LOCALAPPDATA%\Programs\viberdb` to the PATH of the user (`HKCU\Environment`,
  never the system PATH) when it is not there, and tells the other programs: terminals opened after it find
  `viberdb`. `uninstall` takes that entry out; `upgrade` does not add it twice. A directory of `--dir` is
  left to the user, as before. When the Start menu link cannot be saved at once (`install` run twice in a
  row: the link of a second ago is still held), `install` tries again a second later.
* Message records (`messages`, `search`, `events`, the export) have `sender_id`: the contact id of the author,
  the owner's for own messages (in TSV a new column after `sender_phone`). In the web interface a click on who
  reacted opens the card of that person by it: the owner's own reactions no longer open a member whose name
  contains "me" (#284).

## 0.12.0

* The web interface opens the card of a person (the photo and the avatars the backup copy kept, each also in
  full size, the names,
  the phone, the birthday, the messages, the calls, the chats with them) and the members of a group with
  their roles and its joins and leaves; `contacts --id ID` takes one contact.
* The web interface shows every phone, also of people outside the address book (as `--phones`); its date
  fields speak the language of the page (a calendar, DD.MM.YYYY in Russian) (#257).
* `viberdb web --listen ADDRESS:PORT` opens the history to other devices of the network with a password
  (`VIBERDB_WEB_PASSWORD` or `--password-file`): a login page, a growing wait after a wrong password, a
  warning that the connection is not encrypted.
* The web interface downloads a chat as an archive of what `export` writes (the "Export" button: a period,
  the deleted messages only), also several chats in one archive ("Export several chats" over the list of
  chats); the list of chats shows the beginning of the last message (`chats --preview`:
  the fields `preview` and `preview_type`).
* On Windows a link opens in the browser through the protocol handler of the system (`url.dll`): `explorer`
  dropped the link of the web interface (its `?key=`).
* `install` puts a "viberdb" shortcut that opens the web interface (the Start menu, `~/Applications`, the
  applications menu of Linux desktops); `uninstall` takes it away. `viberdb web --idle MINUTES` stops a server
  nobody uses (the shortcut uses 10). On Windows the backup service with `--web` shows an icon in the tray:
  open the archive, stop the backup.
* On Windows a double click on viberdb.exe opens the history in the browser, as the shortcut does; `viberdb`
  with no command in a terminal names `viberdb web` (and still exits with 1). `install` and `upgrade` end with
  how to open the history (the shortcut, `viberdb web`); the first command in a terminal says it once.
* The MCP server has the tool `web`: it opens the history in the browser for the owner and gives the link
  (Claude Desktop too); the skill and `llms.txt` tell an agent to start `viberdb web` when the owner wants to
  look through the history.
* The backup service can serve the web interface of its copy (spec 022): `install --service backup DIR --web
  [--web-port N]`, `[backup] web` and `web_port`, or `backup --follow --web`; port 8423 on this computer, a
  secret kept next to `config.toml` (a bookmark works after restarts); `viberdb web --link` prints the link,
  `web --new-secret` replaces the secret; `viberdb web` with no source opens it when it runs. The pages follow
  the source: new messages, edits, reactions and deletions of a profile appear by themselves, a backup copy
  shows what its next update brought; the first screen shows the copy and whether the service runs.
* `install --service` and `uninstall --service` change only the keys of the service in `[backup]`; they
  dropped the whole table before, the chat filter (`kinds`, `include`, `exclude`) and the own-deletions keys
  with it.
* The documentation and the pages the binary carries are one compressed archive inside it (about 300 KB
  smaller).
* `viberdb web` (spec 022): the history in the browser, served on this machine: a link with a secret opens
  it (the server listens only on this machine, on a port the system gives; `--port`, `--no-open`); the pages
  get the records of the commands, as the MCP tools give them, and cannot write. The list of chats, the messages
  of a chat with files, quotes, reactions, calls and deletion marks, a search with the filters of `search`, English
  and Russian, a narrow screen; the header shows the icons, the version and the site, and offers an update when a
  newer version is out (the only thing the pages may change: `upgrade`, then the server restarts in place).
  Ctrl+C stops it.
* `--since` and `--until` also take `@MS`, the milliseconds of the field `ts` of a record: exact, so going
  page by page does not lose the messages of one second (the web interface pages so).

## 0.11.0

* A negative chat or contact id (a backup copy numbers what the profile lacks below zero) works where an
  id does: `messages -72`, `--chat -72`, `--from -5`; it was taken for an unknown flag.
* `backup --add` no longer splits a direct chat in two when one side knows the person only by the phone and
  the other only by the Viber id: the chat is found by its messages.
* `backup --add` (and the previous history on every update) fills the empty fields of a contact both
  histories have from the other one: the name in the address book, the name the person gave in Viber,
  the phone, the Viber ids; a chat whose partner one machine shows as "Unknown" gets the name the other
  machine knows.
* The kind `community` (communities and channels) in `chats`, `--kind` of `chats` and `search`, and the
  records; they were `group` before.
* A chat filter of the backup copy (spec 021): `[backup] kinds`, `include`, `exclude` in `config.toml`, or
  `backup --kinds`, `--include`, `--exclude` for one run; `backup DIR --dry-run` shows what it takes and
  skips. A skipped chat gives the copy no messages, files or icons, from the profile or from `--add`; a
  change in it alone writes nothing; what the copy has of a chat skipped later stays, not marked deleted.
* `forget` (spec 021): `--kind`, `--excluded` (the chats the chat filter does not take), `--from-sources`,
  `--origin SOURCE` (what one source of `--add` brought; the copy records it now, `info --backup` lists
  `origins`), `--files-only` (the files go, the messages stay, and `backup` does not copy them again); a
  chat chosen whole or left without messages leaves with its record, members and icon.
* `calls` (spec 009): the call log with the other party, `direction`, `call_outcome` (`connected`,
  `not_connected`, `answered_elsewhere`), `duration`, `called_back` of a missed call; `--with`, `--chat`,
  `--since`, `--until`, `--direction`, `--outcome`, `--missed`, `--deleted`; `--summary --by
  with|chat|month|year`; an MCP tool. A `call` record of `messages`, `search`, `watch`, `events` and exports
  has `call_media`, `call_outcome`, `call_type`, `call_status`, `duration`.
* `attachments` (spec 010): without a chat (every chat, newest first), `--type`, `--from`, `--found`,
  `--orphans`, `--summary --by type|chat|from|month` with a total row; records add `chat_id`, `chat`,
  `file_size`, `disk_size`, `forwarded`; with `--plain` the status is `no_profile`; `--copy-to` without a chat
  writes a directory per chat, private files, and refuses a directory inside the profile.
* `links` (spec 010): the addresses of link messages and of `http(s)://` in texts with `url`, `title`, `domain`;
  `--from`, `--since`, `--until`, `--domain` (with subdomains), `--deleted`, `--summary --by
  domain|chat|from|month`; an MCP tool; never opened.
* `stats` (spec 007): counts of messages without any text; a summary, or `--by` one or two of chat, from, type,
  year, month, week, day, hour, weekday (with zeros for periods, hours and days); the filters of `search`;
  `--sort`, `--limit`; an MCP tool.
* `contacts` (spec 006): the fields `client_name`, `birthday`, `in_address_book`; `--chat`, `--with-messages`;
  `-o FILE` writes the address book (`--all-known`: every contact) as vCard (with `--photos`) or CSV, private,
  never inside the profile, and prints a summary.
* `members CHAT` (spec 008): the members with `role`, `messages`, `last`, `is_member`; `--all`, `--role`, `--sort`;
  `--history` the joins, leaves and removals from the service messages of Viber and, in a backup copy, the
  changes it noticed; `chats --member CONTACT` with the `role` of the person; an MCP tool.
* `diff OLD [NEW]` (spec 012): what changed from a backup copy (or another source) to the live history or another
  source: new messages, edits with `old_text`, deletions with the content the old source kept; `--summary`.

## 0.10.1

* The site: a page of questions (opening an encrypted viber.db, export, backup, moving the history, search,
  agents), titles and descriptions of the pages that say what viberdb does, and the program as structured
  data on the home page; `viberdb docs --full` and `llms-full.txt` carry the questions too. No change in
  the program.

## 0.10.0

* `backup --add` takes the avatars of contacts and chats the copy lacks from a source (a profile copy or a backup
  copy), by the id Viber downloaded the picture by (spec 004 FR-025).
* `backup --add` of a profile copy takes the files and thumbnails of messages from its downloads, and an account only
  the sources have gets the files of the source copies too; before, only another backup copy gave files (spec 004
  FR-011).
* `backup --add`: a message only the sources have (not this profile) takes the text of the source that edited
  it last; before, a second source brought only its edit event and the old text stayed (spec 004 FR-008).
* `viberdb mcp` also serves the clients of the earlier MCP revisions (2024-11-05 to 2025-11-25): they begin
  with `initialize` and get results of the revision they agreed on; clients of 2026-07-28 are served as
  before. Before, such a client got only an error: MCP Inspector, Claude Code before the versions of
  2026-07-28 (2.1.277 opens with 2025-11-25) and the catalogs that check a server so (Glama) could not
  use viberdb.
* The skill and the npm page no longer say that `export` writes Markdown: it writes HTML pages, the
  files of the messages and JSON Lines (spec 003 FR-016).

## 0.9.0

* `backup` of an open database (a profile of Viber 13.9-27.3 never encrypted) or of one encrypted with
  reserve 0 failed with "unexpected end of file"; it works now.
* The databases of Viber 13.3-26.8 (Windows 13.9-26.8, Linux 13.3-24.9, macOS 18.6-24.6; schemas
  `13.4.0.0`, `13.9.0.2`, `17.7.1.0`, 18, 40, 45, 48, 51, 52, 59, 60, 67) are read and backed up like those of
  27.x; when the profile reaches 29.x, the backup copy is translated into 83 as from 69 (spec 016).
* `uninstall` waits until the backup service has ended before it goes on: on macOS the service ends a
  moment after `launchctl bootout`, and writing its last changes it could leave the cache that a full
  `uninstall` had just deleted.
* `search` is about 40% faster: it compares the text and the metadata of every message first and reads
  and sorts the whole messages of the matches shown only; the folded text is kept in one buffer, words are
  compared for typos without allocating, the metadata is parsed only where it may hold the query, and the
  names of the chats come without counting their messages (also for `events` and `watch`). On the 70 MB
  history of the work computer: 0.37 s median, 0.62 s at most for 20 searches with filters and patterns.
* `backup` and `backup --follow` do not write the history again when Viber changed only what no record
  shows (read marks, statuses, settings): the manifest keeps a fingerprint of the rows the history shows
  (#191). On the 70 MB history of the work computer an update after such writes costs 0.6 s and writes
  nothing, instead of writing the 70 MB again.
* `backup --add`: a message the source has deleted (for everyone, or marked in its copy) keeps its content
  in the copy, marked deleted in Viber with the earliest time; a time more than a minute away in a source
  gives a line on stderr and the time of the copy stays (spec 004 FR-009, FR-010, FR-026).
* `backup --add` of a source with a newer schema than the copy (the copy of Viber 27.3 and a machine with
  29.x) took nothing and failed; now the copy goes up to the schema of the source and keeps the history
  before in `previous/`, as an update of Viber does (spec 004, 002 FR-025, FR-026).
* `backup --add`: an account only a source has gets a history of its own (spec 004 FR-004); without a
  Viber profile on the machine the sources alone go into the copy, with a line on stderr (FR-024).
* `backup --add`: the files and thumbnails of messages a source copy has are copied from it (spec 004
  FR-011).
* `backup --add`: the journal of members of a source copy no longer repeats the events the copy has (spec
  004 FR-025).
* `backup`: `[backup] keep_own_deletions = "none"` or `forget_own_deletions_in = [chats]` in `config.toml`
  lets what the owner deleted leave the copy at the next run, with its files and without a byte of its
  text; what others deleted stays (spec 020).
* `export` follows `keep_own_deletions` and `forget_own_deletions_in`: what the owner deleted leaves the
  export with its files, and a page of a month left without messages is removed (spec 020 FR-006).
* `viberdb forget DIR`: chosen messages (`--chat`, `--since`, `--until`, `--message`, `--deleted-by-me`)
  leave the backup copy, its older histories and files, and the deletion journal of the cache, with no
  byte of them left; `--dry-run` (spec 020 FR-004, FR-005).
* `forget --export DIR`: the chosen messages leave an export too (its pages written anew); an export no
  longer keeps the page of a month whose every message the owner deleted (spec 020).

## 0.8.0

* `viberdb.exe` has the icon of viberdb (Explorer, the task bar, the Task Manager).
* Schema 86 of Viber 29.11 is read: it has the tables of 85 (it was "newer than this viberdb knows").
* viberdb in the catalogs of agents: the skill `skills/viberdb/SKILL.md` (skills.sh, also carried in
  the binary), a Claude Code marketplace and plugin (the skill and the MCP server through npx), a Gemini
  CLI extension, `viberdb.mcpb` for Claude Desktop in the release, `server.json` in the MCP Registry,
  `context7.json`; `install --skill` and `install --mcp AGENT` connect an installed viberdb, `uninstall`
  removes them, `install` and `upgrade` refresh the skill, `info` shows `agents` (spec 019, #155).
* viberdb on npm: `npx viberdb <command>` and `npm install -g viberdb` (the package `viberdb` runs the
  binary of the platform from `@viberdb/<os>-<cpu>`); `upgrade` of a viberdb from npm defers to npm, and
  the line about a new version names the npm update (spec 019, #155).
* `backup DIR --follow` keeps the backup copy up to date until stopped: after Viber writes, at most
  once per `--every` seconds (default 60), so a message deleted soon after it came stays in the copy;
  Ctrl+C or SIGTERM writes what is not in the copy yet and stops (spec 018, #174).
* `install --service backup DIR` runs it as a user service started at logon (systemd user unit,
  LaunchAgent, task at logon), with `dir` and `every` in `[backup]` of `config.toml`;
  `uninstall --service` removes it, `info` shows `service` (spec 018).
* Once in 7 days a command checks for a new release in the background and the next commands print one
  line on stderr while it is newer; `info` shows the check in `update`; the period is
  `[update] check_days` of the new `config.toml` (0: off), `VIBERDB_NO_UPDATE_CHECK=1` turns it off
  (spec 017, #151).
* viberdb reads an open `viber.db` (old Viber, a profile the server never had encrypted) and one Viber
  encrypted in place with page reserve 0; it finds the format by itself and `info` shows `db_format`
  and `page_reserve`. For such databases the decrypted copy finds the changed pages by their hashes
  (`<phone>.db.pages`); when Viber converts the database the copy is built anew (spec 016 FR-002,
  FR-003, FR-009, FR-012, FR-013).
* `backup DIR --add SOURCE` merges a source into the copy - another backup copy, a profile copy (an
  old one, another machine of the number) or a plain file: it adds what the copy lacks and marks
  nothing deleted; the summary has `added_messages` (spec 004).
* On schema 69 the `text` of a sticker is its number (`Messages.StickerID`), as on 83 and 85 (where
  Viber keeps it in `Events.Body`); `export` gives it as `sticker_id` (spec 003 FR-018).
* `messages`, `search` and `export` show the calls of schema 69 (Viber 27.x and older: `Events.Type`
  1 with a row of `Calls`) as records of type `call`, as on 83 and 85; they were left out (spec 016
  FR-011).
* A backup copy of schema 69 keeps the calls as messages: they count in `messages` of the summary and
  `info`, and a call deleted in Viber stays in the copy marked "deleted in Viber"; before, it was lost
  from the copy at the next `backup` (spec 016 T015).
* On Windows viberdb tries the SID of the current user as the key of the username scheme: profiles
  made by Windows Viber 21.6-26.0 keep this key after updates to 29.x and opened before only with
  `--user <SID>` (#153, spec 016 FR-010).
* `export CHAT... -o DIR` writes chats into a directory a browser opens without viberdb and without a
  network: a table of contents, per chat pages by month with replies, reactions, photos and videos,
  `messages.jsonl` and copies of the files named by time and token; a repeated run updates it (spec
  003).

## 0.7.0

viberdb decrypts the database of Viber itself: Viber, its libraries and `viberdb-unsee` are no longer
needed (spec 001).

Incompatible changes:

* Removed: `get-viber`, `build-helper`, `--viber-dir` and `VIBER_DIR`, `--max-age` and
  `VIBERDB_MAX_AGE`, `viberdb-unsee`. A removed or wrong option exits with code 1, as every error
  (before: 2).
* `info` no longer has `viber_dir`, `viber_found`, `viber_downloaded` and `unsee`; it has `cache`,
  `synced`, `sync` (`fresh`, `current`, `stale`), `sync_report`, `schema_version`,
  `schema_described` and `viber_version`.
* The decrypted copy in the cache is a page-for-page copy of `viber.db` (the same page size, 12
  reserved bytes per page) without the indexes viberdb used to add; copies of earlier versions are
  made again. `decrypt -o` writes the same copy.
* `--refresh` builds the copy anew; without it the copy is synced page by page. `decrypt` without
  `-o` syncs the copy and prints its path instead of decrypting again.

Other changes:

* `backup DIR` keeps a backup copy of the history in `DIR` for cron: the decrypted history of every
  account as an ordinary SQLite file, files of messages, thumbnails and avatars, a manifest and a
  description; messages deleted in Viber stay, marked; the history follows Viber from schema 69 to 83;
  `backup --check [--repair]` checks the copy. The global `--backup DIR` reads the copy with `info`,
  `chats`, `contacts`, `messages`, `search`, `attachments` and `sql`; records of messages deleted in
  Viber have `deleted_in_viber` and `deleted_for` (spec 002).

* viberdb reads `viber.db`, its WAL and `config.db` as bytes, without SQLite locks; only the committed
  transactions of the current WAL generation count, with their checksums checked.
* Before every command the copy is brought up to the live database: only pages with another nonce and
  pages of the WAL are decrypted and written; when nothing changed nothing is written. When Viber keeps
  writing during five reads, the previous copy answers with a warning on stderr.
* `attachments` with `--plain` fails clearly (the files are found next to a profile); `--files`
  with `--plain` warns that there are no local paths (#54).
* A closed stderr no longer stops viberdb with a panic (#54).
* A chat is a group by `ChatInfo.Flags` too, so a group with one other member is no longer shown as
  a direct chat (#50).
* Messages with the same time keep one order: by time, then by event id (#52).
* `upgrade` finds the newest release through `releases/latest`, without the GitHub API (#57).
* CI checks the oldest Rust (1.89) and builds with `--locked` (#57).
* `chats --grep` and `contacts --grep` find phones typed with spaces or dashes (#58).
* An edited message is shown once, with the new text and `edited: true`; the edit itself is no
  longer listed as another message. A message deleted for everyone (code 72) is `deleted`, not
  `service` (#61).
* `watch` follows a running Viber (new messages, edits, reactions, deletions) and `events --after
  CURSOR` gives what came since a cursor; several agents at once share one decrypted copy (#61).
* `watch` and `events` work over the cache and keep nothing of the history in memory (spec 013): every
  sync, whoever runs it, writes the deleted messages into a deletion journal next to the copy (no text,
  30 days, at most 100 000 records), so `events --after` reports deletions too; messages Viber removes
  when it cleans communities are not deletions. Incompatible: the cursor is `EVENT.REACTION.DELETION`
  (three numbers), a cursor of another form exits with code 1; `time` and `ts` of a `deleted` event are
  when the deletion was noticed. `events --wait SECONDS` (up to 120) waits for the first event;
  `--interval` (both commands) takes 0.2-60 seconds. `watch` warns once when the copy lags behind for
  over 30 s, stops when its reader goes or the cache is removed, and builds the copy anew with
  `--refresh` only at the start. Events in TSV have the same columns whatever their kind.
* `sql` only reads: `VACUUM INTO` could write a decrypted copy to any path, and `ATTACH`, temporary
  tables and setting pragmas passed; such statements are refused now (#81).
* The decryption leaves only bytes 16-23 of page 1 in the clear, as Viber's SEE does: the change
  counter (24-27) is decrypted too. `--machine-id` and `<profile>/machine-id` are tried as given and,
  when they have `{`, `}`, `-` or `/`, also without them, so a MachineGuid of Windows with the dashes
  opens the database (#110).
* `chats --grep` and `contacts --grep` ignore case beyond ASCII, "ё" against "е" and the marks around
  names, and find a phone in any form: from 7 digits on the last 9 digits decide (`80291234567` and
  `(029) 123 45 67` find `+375291234567`), fewer digits are a part of the number. `contacts --grep`
  also searches the name a person gave in Viber, `chats --grep` the names and phones of group members;
  each row then has `match` (`name`, `client_name`, `phone`; `name`, `phone`, `member`), in the text
  in brackets (spec 005). A chat given by name or phone is found the same way.
* `search` takes the filters `--from CONTACT|me`, `--type TYPE[,TYPE...]`, `--kind group|direct` and
  `--deleted` and works without a text when a filter is given; it folds "ё" to "е" too. Its records
  have three more fields: `hit`, `block` and `match` (where it matched: `text`, `file_name`, `link`,
  `contact`, `pin`, `invite`, `meta`). When there are more matches than `--limit`, stderr says how
  many. `messages` and `attachments` take `--deleted` (spec 005).
* `search --word` finds whole words, `--regex` a regular expression (case-insensitive, in linear
  time, an error shows its place), `--forms` any form of Russian and English words (Snowball),
  `--fuzzy` words with typos (spec 005). New dependencies: `regex` and `rust-stemmers`.
* `search --context N` (`--context-before N`, `--context-after N`) shows the messages around each
  match in blocks (`hit`, `block`), `--oldest` the oldest first, `--summary --by chat` a row per chat
  with `messages`, `first` and `last` instead of the messages (spec 005).
* Message records of every command (`messages`, `search`, `watch`, `events`) have `forwarded` after
  `edited`: true when Viber keeps a mark of a forward (`Info.generalFwdInfo`, bit 23 of the message
  flag, client flag 4 of an own message), null for a message whose content Viber erased (spec 005).
* Incompatible: the phone of a person who is not in the owner's address book (no `Contact.Name`) is
  shown only with the new global `--phones`: without it `sender_phone` (messages, search, events) and
  the `phone` of `contacts` are null, `chats` leaves it out of `phones`, and such a person without a
  Viber name is `contact N` instead of the phone. `--grep` still finds them by phone (spec 005).
* `viberdb mcp` is an MCP server on stdin and stdout for agents (spec 011): the reading commands are
  its tools with the same parameters and records (64-bit ids as strings), pages with `next`, `events`
  with `wait` and cancellation, the rules of the history at connection and a notice in every result;
  only the revision 2026-07-28 (`server/discover`, no `initialize`). `docs --section TITLE` gives
  one section of the documentation.
* The documentation of the database has pages of its own: the tables of schemas 69, 83 and 85 with
  their columns, units and links, `config.db` and what `sql` reads (Database); the codes and flags
  with their sources (Codes); 10 typical query samples, each for schemas 69, 83 and 85 and tested on
  them (Queries); the supported Viber versions, the old schemas from Viber 13.9 (`13.9.0.2`, 18, 40,
  48, 51, 59, 60, 67) and every transition between them up to 85 (Viber versions). `viberdb docs
  schema` prints them, `docs --full` and the MCP tool `docs` (`topic`) have them. `info` shows the
  string schema of Viber 13.9 as `"13.9.0.2"` (it read as 13), and `schema_described` is true for
  every schema the documentation describes (spec 014, 016).
* The binary carries the documentation in Russian too: `viberdb docs --lang ru` (and the argument
  `lang` of the MCP tool `docs`) prints `llms.txt`, `--full`, `--section` and `docs schema` in Russian;
  `install` writes the Russian `llms.txt` and `llms-full.txt` into `docs/ru/` of the data directory,
  and the site publishes them at `/ru/llms.txt` and `/ru/llms-full.txt` (#147).
* Code 66 is the group service message "a member was added", not a deleted message: its `type` is
  `service` (was `deleted`), and `--deleted` and `--type deleted` no longer find it; 67 (several
  members added) and 69 (a member removed) are `service` too (were `type67`, `type69`) (spec 014).

## 0.6.0

* macOS (Apple Silicon) and Windows (x86_64): the profile, the machine id (`IOPlatformUUID`,
  `MachineGuid`), the Viber installation and its Qt, release files for each platform (#41, #44).
* The helper is built for Linux, macOS and Windows against Qt 6.10, so it works with Viber 27 and 29;
  it takes its arguments as Unicode (paths with Cyrillic user names).
* `decrypt -o` never writes into the Viber profile and replaces an existing file only when it is an
  SQLite database or with `--force` (#45).
* Several viberdb runs at once share one decryption instead of failing (#46).
* Windows: `uninstall` from the installed command, `upgrade` rolls back on failure (#47).
* `attachments --copy-to` takes only safe file extensions (#48).
* The helper fails clearly when it cannot list the database objects and keeps the reason of a failed
  table copy (#51).
* `llms.txt` for agents (#60) and this site in English and Russian (#62).
* The binary carries its files: the helper and the documentation (`viberdb docs`); `install` puts them
  next to the command, `info` shows where the helper comes from (#66, #56).
* One release tag: the release workflow builds the helper and viberdb together; there are no separate
  helper releases any more (`helper-4` was the last) (#69).
* The directory `native/` is now `helper/` (#43).

## 0.5.0

* `--key` must be hex; `--plain FILE --account PHONE` names the owner of a plain copy (#17, #18).
* `search` looks into the text fields of the metadata (file names, links, shared contacts, pins),
  not into JSON keys; `--meta` searches all of it (#20).
* Attachments: md5 only among files of the same size; the localized documents folder; no second
  copies with `--copy-to` (#11, #16, #19).
* The decrypted copy keeps the original schema: keys, types, views, triggers (#15, helper-3).
* Tests for both database layouts (Viber 27.x and 29.x); actions pinned to commit SHAs (#22, #23).

## 0.4.0

* `viberdb install`, `upgrade`, `uninstall` instead of `install.sh`; it runs without installation
  (#32).
* Version tags without the `v` prefix.

## 0.3.0 (tag `v0.3.0`)

* viberdb is a Rust program: one static binary, the same commands; `get-viber` reads the Viber
  package as a stream and keeps only the latest one (#28, #12, #13, #14).
* The Python version is removed.

## 0.2.0 and earlier

The Python version: the commands, the key schemes, the snapshot and the cache, `get-viber`, the
released helper `viber_see`, and the fixes of the first review (#1-#10).
