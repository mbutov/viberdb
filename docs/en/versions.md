# Viber versions and schemas

Which Viber Desktop versions viberdb supports, the schemas of their databases and how Viber changes
a database from one schema to the next. The tables themselves are on [the database page](schema.md),
the codes on [the codes page](codes.md).

## Supported versions

| Viber | Platform | Schema | Database | viberdb |
| --- | --- | --- | --- | --- |
| 13.9.1.10 | Windows | `13.9.0.2` | plain | read |
| 18.8.0.4 | Windows | 18 | plain | read |
| 21.6.0.2 | Windows | 40 | plain; a new profile SEE | read |
| 23.9.0.4 | Windows | 48 | plain; a new profile SEE | read (plain; SEE not checked) |
| 24.5.0 | Windows | 51 | plain; a new profile SEE | read (plain; SEE not checked) |
| 25.9.0 | Windows | 59 | plain; a new profile SEE | read (plain; SEE not checked) |
| 26.0.0 | Windows | 60 | plain; a new profile SEE | read (plain; SEE not checked) |
| 26.8.4 | Windows | 67 | plain; a new profile SEE | read (plain; SEE not checked) |
| 27.3.0 | Windows | 69 | plain; a new profile SEE | read (plain; SEE not checked) |
| 13.3.1.22 | Linux | `13.4.0.0` | plain | read |
| 18.2.0.2 | Linux | `17.7.1.0` | plain | read |
| 21.8.0.11 | Linux | 40 | plain | read |
| 23.2.0.3 | Linux | 45 | plain | read |
| 24.9.0.3 | Linux | 52 | plain | read |
| 18.6.0 | macOS | 18 | plain | read |
| 21.6.0 | macOS | 40 | plain | read |
| 24.4.0, 24.6.0 | macOS | 51 | plain | read |
| 27.3.0.2 | Linux | 69 | SEE | read |
| 29.7.0.15 | Linux | 83 | SEE; an updated profile plain | read |
| 29.9.2 | macOS | the tables of 83; an updated profile 85 | SEE; an updated profile plain | read |
| 29.9.2 | Windows | 85 | SEE | read |
| 29.11 | Windows | 86 | SEE | read |

* "Read": the commands of viberdb read the live profile and its copies, and `backup` keeps them;
  checked on live profiles: the versions of each platform on one profile of the study, updated one
  after another (Windows 13.9 -> 27.3 -> 29.11, Linux 13.3 -> 29.7, macOS 18.6 -> 29.9.2), so the old
  Linux and macOS rows are plain databases; a new profile of those versions was not checked. An
  encrypted profile of Windows 23.9-27.3 has the key viberdb knows (the SID of the user up to 26.0, the
  machine id from 26.8.4), but it was not checked.
* The tables of the history are the same from `13.9.0.2` to 69: viberdb reads them alike, and the
  columns that differ ([Old schemas](#old-schemas)) are not among those it reads. When the profile
  reaches 29.x, `backup` translates its copy into 83 as it does from 69. Viber's own steps up to 69 also
  fix and delete rows (chats without a pair, events without a chat); the translation of viberdb leaves
  the data as it is, so the copy keeps such rows, marked deleted in Viber.
* The schema is the one a version leaves after it starts; a profile of an older version is brought to
  it on the first start. Other releases (19.x, 20.x, 22.x, 28.x) may leave a schema between the
  described ones: its tables are those of the transitions around it. viberdb reads one between
  `13.9.0.2` and 69 like its neighbours; one between 69 and 83 (no release is known to stop there) the
  backup refuses.
* Viber older than 13.9, and the schemas it left (the string steps before `13.9.0.2`), are not
  supported: such a version cannot be installed and checked.

## Plain or encrypted

* Viber 13.9 and 18.8 keep `viber.db` as plain SQLite.
* From Windows 21.6 on, a new profile gets an encrypted database (SQLite SEE): Windows 21.6-26.0 with
  the key of the SID of the Windows user, Windows 26.8.4 and later, Linux and macOS with the key of the
  machine id (see [Keys](keys.md)).
* A profile updated from a plain database stays plain: Viber converts an open database only when its
  server turns the encryption on for the account (`UserSettings.SecuredData` in `config.db`) and the
  database is not larger than a given size. The conversion writes a new file - a copy, encrypted,
  renamed to `viber.db` - with no page reserve (the nonce is zero).
* The format is the profile's, not the version's: the same Viber may have a plain and an encrypted
  database on two profiles.
* viberdb reads all three formats - open, SEE with a reserve of 12, SEE with reserve 0 - and finds the
  format by itself; `info` shows it as `db_format` (`plain` or `see`) and `page_reserve`. When Viber
  converts the database, the next command builds the decrypted copy anew.

## Old schemas

The history tables of every old schema are those of 69: `Events`, `Messages`, `Calls`, `LikeRelation`,
`ChatInfo`, `ChatRelation`, `Contact`, `ChatsMetaData`, `EventsMetaData`, `DownloadFile`,
`UploadFile`, `Reminders`, `RecycleBin`, `Settings`, `Versions`, the views `EventInfo`, `MessageInfo`.
`user_version` is 0 in all of them. They differ from 69 in these points:

| Schema | Viber | Differs from 69 |
| --- | --- | --- |
| `13.4.0.0` | Linux 13.3 | as `13.9.0.2`, but no `Reminders` and no `Messages.AdminsReactions`, `MembersReactions`, `PrevReaction` |
| `13.9.0.2` | 13.9 | `Versions(VersionID, VersionNumber, TimeStamp, Status, Title)`, one row per start with `Status` 3; `Contact` has `ViberContact`, `EncryptedNumber`, `VID` (and an index on `EncryptedNumber`); no `ChatInfo.PGSearchExFlags`; `Reminders` without `DismissTimeStamp`, `Title`, `AdvanceToEvent`, `Flags`; no `ContactMetaData`; no `Messages.SelfReaction`, `PrevSelfReaction`; the views tell a read message by bit 0x80 of `ChatInfo.Flags`, `EventInfo` has no `ChatType`; no indexes `Events(ChatID, Direction, Token)` and `Events(ChatID, ContactID)` |
| `17.7.1.0` | Linux 18.2 | as 18, but `Versions` still in the five columns of `13.9.0.2`: the release stops at the last string step and does not run step 18 |
| 18 | 18.8 | `Versions(VersionNumber, TimeStamp)` as in 69; `ChatInfo.PGSearchExFlags` (the last column); the four columns of `Reminders`; the views of 69 without the reaction columns; `Contact` as in `13.9.0.2`; no `ContactMetaData`, no reaction columns, neither of the two indexes |
| 40 | 21.6 | as 18, but `Contact` without `ViberContact`, and no triggers `delete_contact`, `update_DownloadID` |
| 45 | Linux 23.2 | as 40 (and 48) |
| 48 | 23.9 | as 40 |
| 51 | 24.5 | as 48 plus `ContactMetaData`, `Messages.SelfReaction`, `PrevSelfReaction` (and in the views), the trigger `delete_contact` |
| 52 | Linux 24.9 | as 51 |
| 59 | 25.9 | as 51 plus the trigger `update_DownloadID` |
| 60 | 26.0 | as 59 |
| 67 | 26.8.4 | as 69 without the index `Events(ChatID, ContactID)` |
| 69 | 27.3 | the tables of [schema 69](schema.md#tables-of-schema-69-viber-27x) |

`ChatInfo.PGSearchExFlags` of a database converted from 13.9 is the last column of `ChatInfo`; a
database made by 27.x has it before `MetaData`. Queries name the columns, so the order does not
matter.

## Transitions

Viber changes the schema itself when it starts: it runs every step above the schema of the database,
in order, in the same file. The steps are the same in every version of Viber (only steps that became
empty later differ), so a database comes to the same schema whichever version converts it.
Viber up to 26.0 writes one row of `Versions` per start (the last step), Viber 26.8.4 and later one row
per step. Some indexes and triggers are not made by the steps but at every start.

### 13.9.0.2 to 18

The steps `13.9.0.3`-`17.7.1.0` (35 string steps of Viber 14.0-17.7), then 18.

* Tables and columns: `Reminders` gets `DismissTimeStamp` (15.3), then `Title`, `AdvanceToEvent`,
  `Flags` (17.7.1); `ChatInfo` gets `PGSearchExFlags` (15.3); the views tell a read message by the kind
  of the chat (`PGType`) and get `ChatType` (17.7); the trigger `remove_chat` keeps the metadata of
  types 0 and 9 of a deleted chat (14.6); step 18 makes `Versions` two columns, `VersionNumber` and
  `TimeStamp`.
* Data: chats of kind 1, and chats with bit 0x80 that are not communities, are deleted with their
  events; some bits of `ChatInfo.Flags` are cleared or moved; the pinned message of a chat moves into
  `ChatInfo.MetaData.PinInfo`; communities get metadata of type 6; metadata of chats of types 7 and 9
  and of events of type 3 are deleted; contacts with a phone `em:...` are deleted with their events;
  bots (`MID` `External...`) lose their `Number`; downloads of videos and pictures get a second row;
  the text of a quiz goes into `Body`; the timer of a disappearing message becomes seconds; direct
  chats without events are deleted; messages with client flag 0x80000 are deleted; contacts outside
  the address book without events or chats are deleted, events of a missing contact lose `ContactID`,
  events of a missing chat are deleted; settings are renamed and removed.
* Dropped: `Versions.VersionID`, `Status`, `Title`; the deleted chats, events and contacts above.

### 18 to 40

* Tables and columns: `Contact` is made anew without `ViberContact` (24): the ids stay, a row that
  repeats a unique `Number`, `MID`, `EncryptedNumber`, `EncryptedMID` or `VID` of an earlier one is
  dropped; the triggers `delete_contact` and `update_DownloadID` go with the old table.
* Data: contacts with incoming messages get bit 64 of `ContactFlags` (19); members with role 3
  (watchers) are removed from `ChatRelation` (22); business chats without a business member lose bit 2
  and `MetaData.smb_owner_data` (25); custom stickers become links, type 9 (26); empty
  `Info.pa_message_data` goes (27); business members get another `EncryptedMID` or none (28); chats get
  `MetaData.ContainerInfo` or `ChatContainerInfo` (29, 36); groups without a name get metadata of type
  6 (31); the metadata of type 0 becomes `{"isSubscribed": ...}` (35); contacts outside the address
  book without events and chats are deleted (38); a direct chat with one member gets its second member
  from its events, or is deleted with its events (39); some client flags are cleared (20, 21, 32, 37);
  settings (30, 33, 34, 40).
* Dropped: `Contact.ViberContact`, the two triggers, watchers, the deleted contacts and direct chats
  with their events.

### 40 to 48

* Data only: the placeholder 2147483647 of `ChatInfo.PGLastMessageID` and `LastReadMessageId` becomes
  the last message of the community (45); media messages without the key of their preview lose
  `ThumbnailPath`, and Viber deletes the preview file (46); settings (41-44, 47, 48).
* Dropped: those previews.

### 48 to 51

* Tables and columns: `ContactMetaData(ContactToken, Type, Value)` (49); the trigger `delete_contact`
  again: a deleted contact takes its members rows, events and metadata with it (49);
  `Messages.SelfReaction` and `PrevSelfReaction`, also in the views (51).
* Data: a setting (50).

### 51 to 59

* Data: messages of type 73 are deleted with their files and metadata (54); groups without a `Token`
  are deleted with their events, and direct chats lose their `Token` (55, 57); events without a chat are
  deleted (58); contact metadata of type 4 is deleted (59); settings (56). Steps 52 and 53 are empty.
* Viber 25.9 makes the trigger `update_DownloadID` again at start.
* Dropped: messages of type 73, groups without a token and their events, `ChatInfo.Token` of direct
  chats, events without a chat.

### 59 to 60

Step 60 is empty in the later versions. Viber 26.0 ran at 60 what is step 62 now (the statuses of
sending become 129), so a database of 26.0 has it done; step 62 later does it again, without harm.

### 60 to 67

* Tables and columns: `Contact` is made anew without `EncryptedNumber` and `VID` (63), as at 24:
  duplicates are dropped, the trigger `delete_contact` goes with the old table (Viber 26.8.4 makes it
  again at start); Viber 26.8.4 adds the index `Events(ChatID, Direction, Token)` at start.
* Data: the statuses 128, 132 and 134 become 129 (62); bit 8 of `ContactFlags` is cleared (64); the
  nickname and the avatar of the owner go into `config.db` `Accounts`, the language and the theme into
  `UserSettings` (65, 66); a direct chat keeps exactly two members, the other person and the owner
  with role 1, and is deleted with its events when they cannot be found (67); settings (61, 67).
* Dropped: `Contact.EncryptedNumber`, `VID` and the index on `EncryptedNumber`; direct chats that step 67
  cannot repair, with their events (when `Contact` has no row with the owner's phone, every direct chat).

### 67 to 69

* Data: direct chats without members are deleted with their events (69); step 68 is empty.
* Viber 27.3 adds the index `Events(ChatID, ContactID)` at start.

### 69 to 83

Viber 29.x converts a database of 27.x when it starts the first time (steps 70-83); `viberdb backup`
does the same to the history of a copy with its own queries (checked: on a copy of a real history the
result is that of Viber's steps).

| 69 | 83 |
| --- | --- |
| `Events` + `Messages` (one row per `EventID`) | `Events`: one row per message or call; `EventID` stays; `Messages.Type` -> `MessageType`, `Status` -> `MessageStatus`, `Flag` -> `MessageFlag`, the other columns of `Messages` keep their names |
| `Messages.Body`, `StickerID`, `PttID`, `Subject` | `Events.Body`: the number of a sticker (`StickerID`), the upload id of a voice message (`PttID`, when `Body` is empty), the subject (`Subject`, when `Body` is empty) |
| `Events.Type` 1 + `Calls` | a message of type 80: `Info.desktop_info.call_type` and `call_status` (the codes of `Calls.Type`, `Status`), `Events.Duration` |
| `Events.Type` 3 + `LikeRelation` | `Reactions`: one row per chat, message and person |
| `EventsMetaData`, `Reminders`, `DownloadFile`, `UploadFile` | the same, without the rows of dropped events |
| `ChatInfo`, `ChatRelation`, `Contact`, `ChatsMetaData`, `ContactMetaData`, `Settings`, `RecycleBin`, `Versions` | the same |

* Steps: 70, 71 are empty; 72 queues contacts without a phone for a profile request; 73 wraps the JSON
  list of a formatted message (type 8) as `Info.fmtMsgContent`; 74 marks groups whose pinned message is
  not in the history (metadata of type 6); 75 points the previews of bot media at the media; 76 drops
  the transfers (`DownloadFile`, `UploadFile`) of messages that are not media (types 2, 3, 6, 7, 11, 13,
  14 with a status other than 135); 77-83 build the new `Events` and `Reactions` and drop `Messages`,
  `Calls`, `LikeRelation`, the views, the old triggers and indexes. The triggers and indexes of 83 are
  made at start.
* Reactions: of several likes of one person on one message the newest one stays (one still being sent
  first); `ReactionType` is the kind as text, the emoji for kind 7, empty for a like taken back; the
  previous kind goes into `PrevReactionType`; an own like gets `ContactID` 0; a like without a chat is
  dropped.
* Dropped: `Events.IsRead`, `IsSessionLifeTime`, `Type`; `Messages.PttStatus`, and `Subject`,
  `StickerID`, `PttID` where they do not go into `Body`; the history of likes (only the last one per
  person and its previous kind stay); events of other kinds; the transfers of messages that are not
  media and of calls; rows without a time, direction or token; the views `EventInfo`, `MessageInfo`.

### 83 to 85

Viber 29.9 runs steps 84 and 85. They were not taken from its binary: what they change is unknown. A
profile created by Viber 29.9.2 for Windows has the tables of 83, and viberdb reads it as 83.

### 85 to 86

Viber 29.11 runs step 86 when it starts on a profile of 29.9. Its tables, columns and indexes are those
of 85 (compared on a Windows profile, 2026-12-24); what the step changes in the data is unknown.
viberdb reads 86 as 83.
