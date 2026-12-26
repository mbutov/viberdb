# Viber Desktop database

This page describes the tables of the account database of Viber Desktop for the `sql` command and for
any SQLite program: [the codes](codes.md) of their columns, [query samples](queries.md), [the Viber
versions and schemas](versions.md) with the transitions between them.
Facts come from Viber Desktop for Linux 27.3.0.2 and 29.7.0.15, macOS and Windows 29.9.2, and
Windows 13.9.1.10-27.3.0 installed one over another on one profile; what was only read from the Viber
binary, and not seen in data, is marked on [the codes page](codes.md).

## What `sql` reads

* `viberdb sql QUERY` runs one reading statement on the decrypted copy of the account in the cache
  (`~/.cache/viberdb/<phone>.db`), synced with the profile before the query: the tables of the schema
  of the live profile.
* `viberdb --backup DIR sql QUERY` reads the history of a backup copy (`DIR/<phone>/history-<N>.db`):
  the tables of the newest schema viberdb knows (83) and [the viberdb tables](#viberdb-tables-in-a-backup-copy).
* `viberdb --plain FILE sql QUERY` reads a decrypted copy written by `decrypt -o` or a history of a
  backup copy.
* `sql` only reads: SELECT and the reading pragmas (`table_info`, `index_list`, ...); writes,
  `ATTACH`, `VACUUM INTO`, setting pragmas and extensions are refused with exit code 1.
* The history of a backup copy and a file of `decrypt -o` are plain SQLite files: any SQLite program
  opens them, for example `sqlite3 -readonly DIR/<phone>/history-1.db`. `viber.db` in the profile is
  encrypted and is not for other programs.

## Files

The profile is `~/.ViberPC` on Linux, `~/Library/Application Support/ViberPC` on macOS and
`%APPDATA%\ViberPC` on Windows; the layout inside is the same.

* `config.db` - the accounts and their settings; plain SQLite in every version.
* `<phone>/viber.db` - the history of an account: SQLite SEE (encrypted) or plain SQLite (old
  profiles, see [Viber versions](versions.md)), in WAL mode (`viber.db-wal` holds recent changes).
* `<phone>/data.db` - `DataTable(Key, Category, Value)`, settings of the client, not history.
* `<phone>/Thumbnails/` - previews of photos and videos; `<phone>/Avatars/<Contact.DownloadID>` -
  avatars of contacts (JPEG without an extension); `<phone>/Icons/<ChatInfo.IconID>.jpg` - pictures of
  groups.
* `~/Documents/ViberDownloads/` - received files that were downloaded. Voice messages are not saved.

### config.db

* `Accounts` - one row per account: `ID` (the phone without `+`, the name of the account folder),
  `NickName`, `DownloadID` (own avatar), `PhotoPath`, `IsDefault` (1: the account Viber opens),
  `IsAutoSignIn`, `IsValid`, `TimeStamp` (part of the key, see [Keys](keys.md)), `ActivationVersion`;
  `DeviceKey`, `Token` and `Email` are secrets of the account - viberdb does not print them.
* `CommonSettings(Title, Value)` - settings of the client.
* `UserSettings(ID, Title, Value)` - settings of an account (`ID` = `Accounts.ID`), for example
  `UILanguage`, `ViberThemeId`; `SecuredData` turns on the encryption of an open database (see
  [Viber versions](versions.md)).

## The schema of a database

* `Versions(VersionNumber, TimeStamp)` - a row per step of the schema Viber ran: `69.0.0.0`,
  `83.0.0.0`, ...; the last row is the schema of the database, `TimeStamp` is in seconds (Unix time).
  Viber 13.9 has another table, `Versions(VersionID, VersionNumber, TimeStamp, Status, Title)`, with
  the string schema `13.9.0.2`.
* `Settings` row `ViberVersion` - the Viber that wrote the database last.
* `viberdb info` shows both for each account: `schema_version`, `viber_version`, and
  `schema_described` (false: this documentation does not describe the schema, the samples may not
  fit).
* The tables tell the two generations apart: `Events.MessageType` exists only in the tables of 29.x
  (83, 85, 86); without it the database has the tables of 27.x and older (69 and the old schemas).

```sql
select VersionNumber, datetime(TimeStamp, 'unixepoch') from Versions order by rowid;
select Value from Settings where Title = 'ViberVersion';
```

## Times and ids

* `TimeStamp` of events, reactions and chats - milliseconds since 1970-01-01 UTC; local time:
  `datetime(TimeStamp / 1000, 'unixepoch', 'localtime')`.
* `EventID`, `ChatID`, `ContactID`, `ReactionID` - numbers of this database (`AUTOINCREMENT`); another
  installation numbers the same history anew.
* `Events.Token` - the global id of a message: the same on every device of the account and for every
  member of the chat. Replies, edits and reactions name messages by it.
* `ChatInfo.Token` - the global id of a group or community; empty for direct chats (a direct chat is
  known by the other person).
* `Contact.MID` - the member id of a person in Viber; service messages name members by it.

## Tables of schema 69 (Viber 27.x)

Schema 69 has the history in `Events` (one row per event) with the content in `Messages`, calls in
`Calls`, likes as events joined by `LikeRelation`.
The old schemas (`13.9.0.2`-67) have the same tables with a few columns more or less, see
[Viber versions](versions.md).

### Events

One row per event: a message, a call, a like.

| Column | Meaning |
| --- | --- |
| `EventID` | id of the event; `Messages`, `Calls`, `LikeRelation`, `DownloadFile`, `UploadFile`, `EventsMetaData`, `Reminders` join by it |
| `TimeStamp` | time, ms UTC |
| `Direction` | 0 incoming, 1 outgoing (own) |
| `Type` | 0 message, 1 call, 3 like ([codes](codes.md#eventstype-schema-69)) |
| `ChatID` | the chat (`ChatInfo`) |
| `ContactID` | the author (`Contact`); own likes may have none - use `Direction` |
| `Token` | global id of the message |
| `Flags` | flags of the event (meaning not known) |
| `IsRead` | 1 when read |
| `IsSessionLifeTime`, `ContactLongitude`, `ContactLatitude`, `SortOrder`, `Seq` | internal: order and service fields |

### Messages

The content of a message or a like event, one row per `EventID`.

| Column | Meaning |
| --- | --- |
| `EventID` | the event |
| `Type` | message type ([codes](codes.md#message-types)) |
| `Status` | status ([codes](codes.md#message-status)) |
| `Body` | the text; for a like - the `Token` of the liked message; for a service message - member ids |
| `Subject` | a subject (rare; 29.x puts it into `Body` when `Body` is empty) |
| `Info` | JSON: files, replies, edits, forwards, previews ([keys](codes.md#info-json)) |
| `Flag` | message flag, bits ([codes](codes.md#message-flag)) |
| `ClientFlag` | client flag, bits ([codes](codes.md#client-flag)) |
| `PayloadPath` | the local path of the file of the message, when it was downloaded |
| `ThumbnailPath` | the local path of the preview |
| `StickerID` | the number of a sticker (type 4) |
| `PttID` | the upload id of a voice message (type 6), not a file |
| `PttStatus` | state of a voice message |
| `Duration` | duration of a voice message, ms |
| `PGMessageId` | the number of the message in a community |
| `PGIsLiked` | on a like event: the kind of the like ([codes](codes.md#reaction-kinds)) |
| `PGLikeCount`, `FollowersLikeCount` | counts of likes |
| `MembersReactions`, `AdminsReactions` | counts of reactions by kind, JSON `{"<kind>": <count>}` (from Viber 21.6) |
| `PrevReaction` | the previous kind of a changed like |
| `SelfReaction`, `PrevSelfReaction` | the emoji of a reaction of kind 7 (from schema 51) |
| `AppId` | the id of a bot or app |

### Calls

One row per call: `EventID`, `Type` (call type), `Status` (the outcome), `Duration` (seconds), see
[codes](codes.md#calls).

### LikeRelation

`LikeEventID` (the `EventID` of a like event) and `MessageToken` (the `Token` of the liked message).

### ChatInfo

One row per chat.

| Column | Meaning |
| --- | --- |
| `ChatID` | id of the chat |
| `Name` | the name of a group or community; empty for a direct chat |
| `Token` | global id of a group or community; empty for direct chats |
| `Flags` | bits; 4 - a group or community ([codes](codes.md#chat-flags)) |
| `PGType` | 255 group or direct chat, 3 community or channel ([codes](codes.md#chat-kind)) |
| `TimeStamp` | ms UTC |
| `IconID` | the picture of a group: `<phone>/Icons/<IconID>.jpg` |
| `BackgroundID` | the background |
| `LastReadMessageToken`, `LastSeenMessageToken` | the `Token` of the last read and seen message |
| `LastReadMessageId`, `PGLastMessageID` | in a community: the `PGMessageId` of the last read and of the last message |
| `MetaData` | JSON: the pinned message (`PinInfo`), folders, business data |
| `PGUri`, `PGRevision`, `PGCountry`, `PGTags`, `PGTabLine`, `PGWatchersCount`, `PGSearchFlags`, `PGSearchExFlags`, `PGLongtitude`, `PGLatitude` | community fields |

### ChatRelation

The members of chats: `ChatID`, `ContactID`, `PGRole` (role, [codes](codes.md#member-roles)).
A direct chat has two rows: the owner and the other person.
Communities often have no row for the owner; Viber does not keep the time a member joined.

### Contact

One row per person Viber knows: the address book, members of groups, authors of messages.

| Column | Meaning |
| --- | --- |
| `ContactID` | id of the contact |
| `Name` | the name in the owner's address book (may have the isolation marks U+2068 and U+2069) |
| `ClientName` | the name the person set in Viber |
| `Number` | the phone |
| `MID`, `EncryptedMID` | member ids in Viber |
| `ABContact` | 1 - in the address book |
| `DownloadID` | the avatar: `<phone>/Avatars/<DownloadID>` |
| `DateOfBirth` | `YYYY-MM-DD` |
| `ContactFlags`, `SortName`, `Timestamp` | flags, sort key, time of the change |

The account owner is the contact whose `Number` is the phone of the account (usually `ContactID` 1).

### Other tables

* `ChatsMetaData(ChatToken, Type, Value)` - metadata of chats by `ChatInfo.Token` (for a direct chat
  the `MID` of the other person).
* `ContactMetaData(ContactToken, Type, Value)` - metadata of contacts by `Number`, `MID` or
  `EncryptedMID` (from schema 49).
* `EventsMetaData(EventID, Type, Value)` - metadata of events.
* `DownloadFile(DownloadID, EventID, Type, DownloadStatus, TempFileName, Checksum)` - downloads of files
  of messages; `UploadFile(EventID, ObjectID, EncryptionParams, Checksum)` - uploads.
* `Reminders(ChatID, EventID, RepeatMode, TimeStamp, OriginalTimeStamp, DismissTimeStamp, Title,
  AdvanceToEvent, Flags)` - reminders on messages.
* `RecycleBin(DownloadID, Type)` - files Viber is to delete (avatars, previews, icons).
* `Settings(Title, Value)` - settings of the account, `ViberVersion` among them.
* `Versions` - the schema (above).
* Views `EventInfo`, `MessageInfo` - `Events` joined with `Messages`, `Calls` and `ChatInfo`, as
  Viber reads them; schema 69 and older only.

Links: `Events.ChatID` -> `ChatInfo.ChatID`, `Events.ContactID` -> `Contact.ContactID`,
`Messages.EventID` and `Calls.EventID` -> `Events.EventID`, `LikeRelation.LikeEventID` ->
`Events.EventID`, `LikeRelation.MessageToken` -> `Events.Token`, `ChatRelation` -> `ChatInfo`
and `Contact`, `Info.quote.token` and `Info.edit.token` -> `Events.Token`.

## Tables of schemas 83 and 85 (Viber 29.x)

Schema 83 (Viber 29.7) keeps one row per message or call in `Events` and reactions in `Reactions`;
there is no `Messages`, `Calls`, `LikeRelation` and no views. Schemas 85 (Viber 29.9.2) and 86 (Viber
29.11) have the same tables. The other tables are those of 69. How a history of 69 becomes 83 is in
[Viber versions](versions.md#69-to-83).

### Events

| Column | Meaning |
| --- | --- |
| `EventID`, `TimeStamp`, `Direction`, `ChatID`, `ContactID`, `Token`, `Flags`, `SortOrder`, `Seq`, `ContactLongitude`, `ContactLatitude` | as in 69 |
| `MessageType` | message type ([codes](codes.md#message-types)); 80 - a call |
| `MessageStatus` | status ([codes](codes.md#message-status)) |
| `Body` | the text; for a sticker its number; for a voice message its upload id; for a service message member ids |
| `Info` | JSON; for a call `desktop_info.call_type` and `call_status` |
| `MessageFlag`, `ClientFlag` | the flags of 69 `Messages.Flag` and `ClientFlag` |
| `Duration` | a call: seconds; a voice message: ms |
| `PayloadPath`, `ThumbnailPath`, `PGMessageId`, `PGIsLiked`, `PGLikeCount`, `AppId`, `FollowersLikeCount`, `AdminsReactions`, `MembersReactions`, `PrevReaction`, `SelfReaction`, `PrevSelfReaction` | as in 69 `Messages` |

There is no `Events.Type`, `IsRead`, `IsSessionLifeTime`, `Subject`, `StickerID`, `PttID`,
`PttStatus`.

### Reactions

One row per chat, message and person: the newest reaction.

| Column | Meaning |
| --- | --- |
| `ReactionID` | id of the reaction |
| `ChatID` | the chat |
| `MessageToken` | the `Token` of the liked message |
| `ContactID` | who reacted: own reactions have the owner's contact (0 when they came from 69) |
| `ReactionType` | the kind as text: `1`-`6`, the emoji of kind 7, empty - taken back ([codes](codes.md#reaction-kinds)) |
| `PrevReactionType` | the previous kind |
| `TimeStamp` | ms UTC |
| `Token` | the id of the reaction on the server, 0 when not known |
| `Status` | status, as of a message |
| `Seq`, `SentReactionType`, `SentToken` | the state of sending |

Links: `Reactions.ChatID` -> `ChatInfo.ChatID`, `Reactions.MessageToken` -> `Events.Token`,
`Reactions.ContactID` -> `Contact.ContactID`; the rest as in 69.

## viberdb tables in a backup copy

The history of a backup copy (`DIR/<phone>/history-<N>.db`) has the tables of Viber as in the profile
when the copy was updated last, with the rows the profile no longer has, and three tables of viberdb.
Times are epoch ms (UTC), as `TimeStamp`. Viber's triggers are not in the copy.

* `ViberdbDeleted(EventID, Token, Noticed, DeletedFor)` - messages deleted in Viber after they got
  into the copy: the row in `Events` (and `Messages` in 27.x) keeps the content it had; `Noticed` is
  when the deletion was noticed; `DeletedFor` is `everyone` (the profile has it as code 72) or `me`
  (gone from the profile: deleted for oneself, the chat cleared, the history not restored). A message
  older than the oldest message of the profile, or a post of a community older than the oldest one left
  there (pins aside), is kept without a mark.
* `ViberdbOrigin(EventID, Token, Schema, Profile, Source)` - only messages that are not as Viber stores
  them: `Schema` is the schema viberdb translated the row from (69); `Profile` is 0 for a message the copy
  never saw in the profile; `Source` is the source of `backup --add` that brought it, as it was given
  (since viberdb 0.11.0; null before). No row: the message is as Viber stores it.
* `ViberdbMembers(ChatID, ContactID, Change, Noticed)` - changes of the members of chats noticed by the
  copy: `Change` is `joined` or `left`. `ChatRelation` holds the members of the profile; who left stays
  in `Contact`.

Rows the profile no longer has keep their `EventID`, `ContactID`, `ChatID` and `ReactionID` when the
profile does not use them; otherwise they get negative ids (Viber's are positive). Contacts and chats
of the copy are matched with those of the profile by `MID` or phone and by `ChatInfo.Token` or the
other person, so a profile numbered anew (a new installation) is joined correctly.

```sql
-- messages deleted in Viber, newest first
select datetime(d.Noticed / 1000, 'unixepoch', 'localtime') noticed, d.DeletedFor, e.ChatID, e.Body
  from ViberdbDeleted d join Events e on e.EventID = d.EventID order by d.Noticed desc;
```
