# Viber Desktop database

Observed in Viber Desktop for Linux 27.3.0.2 and 29.7.0.15, macOS and Windows 29.9.2; codes may
change between versions.
`viberdb` tells the two layouts apart by the column `Events.MessageType`.

## Files

The profile is `~/.ViberPC` on Linux, `~/Library/Application Support/ViberPC` on macOS and
`%APPDATA%\ViberPC` on Windows; the layout inside is the same.

* `~/.ViberPC/config.db` - accounts (`Accounts`: `ID` = phone number,
  `NickName`, `TimeStamp`, `IsDefault`), settings; not encrypted.
* `~/.ViberPC/<phone>/viber.db` - history, encrypted, in WAL mode
  (`viber.db-wal` holds recent changes).
* `~/.ViberPC/<phone>/Thumbnails/` - previews of photos and videos.
* `~/Documents/ViberDownloads/` - received files that were downloaded.

## Main tables of viber.db (27.x)

* `Events` - one row per event: `EventID`, `TimeStamp` (epoch ms, UTC),
  `Direction` (0 incoming, 1 outgoing), `Type`, `ChatID`, `ContactID`
  (author), `Token` (global id of the message), `Seq`.
* `Messages` - content of events, joined by `EventID`: `Type`, `Body`,
  `Info` (JSON), `PayloadPath`, `ThumbnailPath`.
* `ChatInfo` - chats: `ChatID`, `Name` (groups; empty for direct chats),
  `Token`, `Flags`.
* `ChatRelation` - members: `ChatID`, `ContactID`, `PGRole`.
* `Contact` - `ContactID`, `Name`, `ClientName`, `Number`, `MID`.
  Names may contain Unicode isolation marks U+2068/U+2069.
  The account owner is the contact whose `Number` is the account phone
  (usually `ContactID` 1).
* `Calls` - calls, joined to `Events` by `EventID`.
* `Settings` - `Title`, `Value`, for example `ViberVersion`.

## Changes in 29.x

* `Messages` and `Calls` are gone: `Events` itself has `MessageType` (the
  codes of `Messages.Type` below), `Body`, `Info`, `PayloadPath`,
  `ThumbnailPath`, `Duration`; there is no `Events.Type`.
* Every row of `Events` is a message or a call; reactions moved to
  `Reactions`: `ChatID`, `MessageToken` (the `Token` of the liked message),
  `ContactID` (the owner's own reactions have the owner's contact),
  `ReactionType`, `TimeStamp`, `Token`.

## Events.Type (27.x)

* 0 - message, see `Messages.Type`.
* 3 - reaction (like); `Messages.Body` is the `Token` of the liked message.

## Messages.Type (27.x), Events.MessageType (29.x)

| Code | Meaning | Notes |
|---|---|---|
| 1 | text | `Body` |
| 2 | photo | `Info.fileInfo`, file in `PayloadPath` if downloaded |
| 3 | video | as photo |
| 4 | sticker | |
| 5 | location | |
| 6 | voice | seen in 29.x: `Info.audio_ptt`, `Body` is the upload id of the voice message (not a file) |
| 7 | voice | |
| 8 | formatted | seen in 29.x: `Info.fmtMsgContent`, text in `Body` |
| 9 | link | `Body` or `Info.URL`, preview in `Info` |
| 10 | contact | `Info.Name`, `Info.PhoneNumber` |
| 11 | file | `Info.fileInfo.FileName` |
| 15 | pin | `Info.pin` with the pinned text |
| 66 | service | a member was added to a group: `Body` is the member id (MID) |
| 72 | deleted for everyone | the original row turns into it: `Body` and `Info` are cleared |
| 67, 69 | service | several members were added, a member was removed by an admin |
| 77 | service | a member left the group |
| 80 | call | seen in 29.x: `Info.desktop_info.call_type`, `call_status` |

Code 7 comes from the Viber protocol and was not seen in the test data.
Unknown codes are reported as `typeN`: 29.x also has 0 (no text) and 65 (service-like, with `Body`).

## Info JSON

* `fileInfo`: `FileName`, `FileSize`, `FileExt`, `FileHash` (base64 MD5 of
  the file, useful to find a downloaded copy), `mediaInfo`.
* `quote`: reply - `token` and `text` of the quoted message.
* `edit`: the event is an edit - `token` of the edited message (or of an earlier edit). The edited
  message is changed in place (new `Body`, `Info.desktop_info.edit_token`); seen in 27.x and 29.x.
* `messageReactions`: counts of reactions.
* `pin`: pinned message.
* `generalFwdInfo`: the message was forwarded (the number of forwards, the kind and id of the source
  chat). Incoming forwards also have bit 23 (0x800000) of `Messages.Flag` (27.x) or
  `Events.MessageFlag` (29.x), the only mark of forwards older than the key (about 2021); an own forward
  of 29.9.2 had client flag 4 (`ClientFlag`). `Info.desktop_info.hasForwardIndication` is on only a part
  of them. viberdb shows any of these marks as `forwarded`.

## From schema 69 to 83

Viber 29.x changes the database of 27.x when it starts the first time; `viberdb backup` does the same to
the history of a copy (the change was worked out from Viber 29.7; viberdb uses its own queries):

* `Messages` and `Calls` go into `Events`: one row per message or call, `Messages.Type` becomes
  `MessageType`, `Status` `MessageStatus`, `Flag` `MessageFlag`; `EventID` stays.
* `Body` takes the sticker number (`StickerID`), the id of a voice message (`PttID`, when `Body` is
  empty) or the subject (`Subject`, when `Body` is empty).
* A call is a message of code 80: `Info.desktop_info.call_type` and `call_status` (codes of
  `Calls.Type` and `Calls.Status`), the duration in `Duration`.
* Likes (`Events.Type` 3 with `LikeRelation`) become `Reactions`: one row per chat, message and person,
  the newest like (one still being sent first); `ReactionType` is the kind as text, an emoji for kind
  7, empty for a like taken back.
* Lost: `Events.IsRead`, `IsSessionLifeTime` and `Type`, `Messages.PttStatus`, the history of likes
  (only the last one per person stays), events of other kinds, transfers (`DownloadFile`,
  `UploadFile`) of messages that are not media and of calls, rows without a time, direction or token.
* Formatted messages (code 8) keep their JSON list as `Info.fmtMsgContent`.

Schemas 83 and 85 have the same tables.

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
* `ViberdbOrigin(EventID, Token, Schema, Profile)` - only messages that are not as Viber stores them:
  `Schema` is the schema viberdb translated the row from (69); `Profile` is 0 for a message the copy
  never saw in the profile. No row: the message is as Viber stores it.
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
