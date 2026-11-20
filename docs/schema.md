# Viber Desktop database

Observed in Viber Desktop 27.3.0.2 for Linux; codes may change between
versions.

## Files

* `~/.ViberPC/config.db` - accounts (`Accounts`: `ID` = phone number,
  `NickName`, `TimeStamp`, `IsDefault`), settings; not encrypted.
* `~/.ViberPC/<phone>/viber.db` - history, encrypted, in WAL mode
  (`viber.db-wal` holds recent changes).
* `~/.ViberPC/<phone>/Thumbnails/` - previews of photos and videos.
* `~/Documents/ViberDownloads/` - received files that were downloaded.

## Main tables of viber.db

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

## Events.Type

* 0 - message, see `Messages.Type`.
* 3 - reaction (like); `Messages.Body` is the `Token` of the liked message.

## Messages.Type

| Code | Meaning | Notes |
|---|---|---|
| 1 | text | `Body` |
| 2 | photo | `Info.fileInfo`, file in `PayloadPath` if downloaded |
| 3 | video | as photo |
| 4 | sticker | |
| 5 | location | |
| 7 | voice | |
| 8 | animation | |
| 9 | link | `Body` or `Info.URL`, preview in `Info` |
| 10 | contact | `Info.Name`, `Info.PhoneNumber` |
| 11 | file | `Info.fileInfo.FileName` |
| 15 | pin | `Info.pin` with the pinned text |
| 66 | deleted message | `Body` is the member id |
| 72, 77 | service | no text |

Codes 5, 7 and 8 come from the Viber protocol and were not seen in the test
data; unknown codes are reported as `typeN`.

## Info JSON

* `fileInfo`: `FileName`, `FileSize`, `FileExt`, `FileHash` (base64 MD5 of
  the file, useful to find a downloaded copy), `mediaInfo`.
* `quote`: reply - `token` and `text` of the quoted message.
* `messageReactions`: counts of reactions.
* `pin`: pinned message.
