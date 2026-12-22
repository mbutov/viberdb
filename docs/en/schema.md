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
| 6 | voice | seen in 29.x: `Info.audio_ptt`, `Body` is a file id |
| 7 | voice | |
| 8 | formatted | seen in 29.x: `Info.fmtMsgContent`, text in `Body` |
| 9 | link | `Body` or `Info.URL`, preview in `Info` |
| 10 | contact | `Info.Name`, `Info.PhoneNumber` |
| 11 | file | `Info.fileInfo.FileName` |
| 15 | pin | `Info.pin` with the pinned text |
| 66 | deleted message | `Body` is the member id |
| 72 | deleted for everyone | the original row turns into it: `Body` and `Info` are cleared |
| 77 | service | no text |
| 80 | call | seen in 29.x: `Info.desktop_info.call_type`, `call_status` |

Code 7 comes from the Viber protocol and was not seen in the test data.
Unknown codes are reported as `typeN`: 29.x also has 0 (no text) and 65, 67,
69 (service-like, with `Body`).

## Info JSON

* `fileInfo`: `FileName`, `FileSize`, `FileExt`, `FileHash` (base64 MD5 of
  the file, useful to find a downloaded copy), `mediaInfo`.
* `quote`: reply - `token` and `text` of the quoted message.
* `edit`: the event is an edit - `token` of the edited message (or of an earlier edit). The edited
  message is changed in place (new `Body`, `Info.desktop_info.edit_token`); seen in 27.x and 29.x.
* `messageReactions`: counts of reactions.
* `pin`: pinned message.

## viberdb marks

Data that viberdb itself adds to the history database of a backup snapshot (`viberdb backup`, from the
version that introduces it); the live Viber database and the cache never have it.

* `ViberdbDeleted` - messages deleted in Viber after an earlier snapshot. The row of the message in the
  Viber tables is the earlier one, with its text and file; this table marks it: `EventID` (the row in
  the snapshot database), `Token`, `NoticedAt` (epoch ms, when viberdb noticed the deletion),
  `DeletedFor` (`everyone` - deleted for everyone, `me` - gone from the profile: deleted for oneself or
  the chat was cleared).
* Records of marked messages carry `deleted_in_viber` (local time of `NoticedAt`) and `deleted_for`;
  other records have neither field.
