# Codes of the database

The values of the columns of [the database](schema.md) that queries need.
Each code has its source:

* `seen` - in the data of the named versions (L - Linux, M - macOS, W - Windows);
* `binary` - from the Viber binary (names of enumerations, the steps of the schema), not checked on
  data;
* `unknown` - seen, but the meaning is not known.

Codes may change between versions; one not listed here is unknown. viberdb prints a message type
without a word as `typeN`, and a message without a type as `unknown`.

## Events.Type (schema 69)

Schema 69 and older; 83, 85 and 86 have no `Events.Type`.

| Code | Meaning | Source |
| --- | --- | --- |
| 0 | a message, the content in `Messages` | seen: L 27.3, W 13.9-27.3 |
| 1 | a call, the row in `Calls` (`messages` prints it as type `call`) | seen: L 27.3, W 13.9 |
| 3 | a like: `Messages.Body` and `LikeRelation.MessageToken` are the `Token` of the liked message, `Messages.PGIsLiked` its kind | seen: L 27.3, W 18.8-27.3 |

Other codes were not seen; the transition to 83 drops them.

## Message types

`Messages.Type` (69), `Events.MessageType` (83, 85, 86); the word is the `type` viberdb prints.

| Code | `type` | Meaning | Source |
| --- | --- | --- | --- |
| 0 | `type0` | an empty placeholder in a community: no text, no author, status 135 | unknown: L 27.3, 29.7 |
| 1 | `text` | text, in `Body` | seen: all |
| 2 | `photo` | a photo: `Info.fileInfo`, the file in `PayloadPath` when downloaded, the preview in `ThumbnailPath` | seen: all |
| 3 | `video` | a video, as a photo | seen: L 27.3, 29.7 |
| 4 | `sticker` | a sticker: its number in `StickerID` (69) or `Body` (83, 85, 86) | seen: L 27.3, 29.7 |
| 5 | `location` | a location | seen: L 29.7 |
| 6 | `voice` | a voice message: the upload id in `PttID` (69) or `Body` (83, 85, 86), `Duration` in ms; the file is not saved | seen: L 27.3, 29.7 |
| 7 | `voice` | a voice message (an older kind) | binary |
| 8 | `formatted` | text with formatting in `Body`; the parts in `Info` (a JSON list in 69, `Info.fmtMsgContent` in 83, 85, 86) | seen: L 27.3, 29.7 |
| 9 | `link` | a link with a preview (`Info.URL`, `Title`, `Text`); also custom stickers since schema 26 | seen: L 27.3, 29.7, W 27.3 |
| 10 | `contact` | a shared contact: `Info.Name`, `Info.PhoneNumber` | seen: L 29.7, W 13.9-27.3 |
| 11 | `file` | a file: `Info.fileInfo.FileName` | seen: all |
| 13, 14 | `type13`, `type14` | media messages of other kinds | binary |
| 15 | `pin` | a pin: `Info.pin` with the pinned text | seen: L 27.3, 29.7, W 27.3 |
| 65 | `type65` | a group service message | unknown: L 29.7 (one) |
| 66 | `service` | a group service message: the author added a member; `Body` is the `MID` of the member; not written for the members of a new group on the side of its creator | seen: L 27.3, 29.7, W 29.9.2 (test group) |
| 67 | `service` | the author added several members; `Body` - their `MID`, separated by commas | seen: L 29.7 (one, low confidence) |
| 69 | `service` | an admin removed a member; `Body` is the `MID` of the member | seen: L 29.7, W 29.9.2 (test group) |
| 72 | `deleted` | deleted for everyone: the row stays, `Body` and `Info` are cleared | seen: all |
| 73 | `type73` | Viber deletes these messages at schema 54 | binary |
| 77 | `service` | a member left the group; `Body` - `MID`, the first is the author | seen: L 27.3, 29.7, W 29.9.2 (test group) |
| 80 | `call` | a call (83, 85, 86): `Info.desktop_info.call_type`, `call_status`, `Duration` | seen: L 29.7, W 29.9.2 |

An edit is a message of its own (type 1 with `Info.edit`), see [Info JSON](#info-json).

## Message status

`Messages.Status` (69), `Events.MessageStatus` (83, 85, 86).

| Code | Meaning | Source |
| --- | --- | --- |
| 0 | not an own sent message (incoming, service); own likes before Viber 26.8.4 | seen: W 13.9-27.3, meaning not checked |
| 128 | being sent | binary |
| 129 | own deletions and likes since Viber 26.8.4; schema 62 turns the states of sending into it | seen: W 26.8.4-27.3 |
| 130 | own, delivered | seen: W 13.9-27.3 |
| 132, 134 | states of sending; schema 62 turns 128, 132 and 134 into 129 | binary |
| 135 | community placeholders (type 0); the transition to 83 drops the file transfers of such messages | unknown: L 27.3, 29.7, W 27.3 |

## Direction

`Events.Direction`: 0 incoming, 1 outgoing (own). Seen: all.

## Message flag

Bits of `Messages.Flag` (69), `Events.MessageFlag` (83, 85, 86); the names are those of the enumeration in
the binary.

| Bit | Value | Meaning | Source |
| --- | --- | --- | --- |
| 0 | 0x1 | a system message | binary |
| 1 | 0x2 | a push was sent | seen: L 29.7 (service messages) |
| 2 | 0x4 | a join message | binary |
| 6 | 0x40 | read | seen: L 29.7 (service messages) |
| 9 | 0x200 | not acknowledged | seen: L 29.7 (type 0) |
| 12 | 0x1000 | a secure (end-to-end) message | seen: L 29.7, incoming |
| 14 | 0x4000 | forwarded from a community | seen: L 27.3 |
| 16 | 0x10000 | joined the group by a link | binary |
| 23 | 0x800000 | forwarded (incoming); the only mark of forwards older than `generalFwdInfo` (about 2021); viberdb prints `forwarded` | seen: L 27.3, 29.7 |

## Client flag

Bits of `Messages.ClientFlag` (69), `Events.ClientFlag` (83, 85, 86).

| Value | Meaning | Source |
| --- | --- | --- |
| 0x4 | an own forward; viberdb prints `forwarded` | seen: W 29.9.2 (one) |
| 0x8 | a photo or picture sent | seen: W 13.9-27.3 |
| 0x40 | the original of an edited message (it has the new text) | seen: W 13.9-27.3 |
| 0x100 | an edit event | seen: W 13.9-27.3 |
| 0x600 | a poll; Viber 15.8 put the text of a quiz into `Body` | binary |
| 0x80000 | messages Viber 16.7 deleted | binary |
| 0x1000000 | a disappearing message: `Body` is its timer in seconds since Viber 16.8 | binary |
| 0x600000 | cleared by some steps of the schema | binary |
| 0x1, 0x9, 0x49, 0x101 | combinations of the above with bit 0x1 | unknown: W 13.9-27.3 |

## Chat flags

Bits of `ChatInfo.Flags`.

| Value | Meaning | Source |
| --- | --- | --- |
| 0x4 | a group or community (viberdb: `kind` group) | seen: all |
| 0x2 | a business chat (`MetaData.smb_owner_data`) | binary |
| 0x8 | a chat Viber gives `MetaData.ContainerInfo.ContainerPinTime` (meaning not known) | binary |
| 0x80 | a community, read by `PGMessageId`, in Viber before 17.7 | binary |

## Chat kind

`ChatInfo.PGType`.

| Code | Meaning | Source |
| --- | --- | --- |
| 255 | a group or a direct chat (tell them by `Flags` bit 4) | seen: all |
| 3 | a community or channel | seen: all |
| 0 | a chat read like 255 by the views of Viber | binary |
| 1 | deleted by Viber 14.0 | binary |

## Member roles

`ChatRelation.PGRole`. The values come from the order of an enumeration of the binary (old member,
member, administrator, watcher, limited member) and agree with the data (medium confidence).

| Code | Meaning | Source |
| --- | --- | --- |
| 0 | an old member | binary |
| 1 | a member; both sides of a direct chat | seen: L 27.3, 29.7, W 29.9.2 |
| 2 | an administrator (in a group usually its creator) | seen: L 27.3, 29.7, W 29.9.2 |
| 3 | a watcher (subscriber of a community); Viber removes these rows at schema 22 | binary |
| 4 | a member with limits | seen: L 27.3 (one) |

## Calls

`Calls.Type` and `Calls.Status` (69), `Info.desktop_info.call_type` and `call_status` (83, 85, 86): one
scale. `Calls.Duration` (69) and `Events.Duration` (83, 85, 86) are seconds.

| Field | Code | Meaning | Source |
| --- | --- | --- | --- |
| type | 0 | audio and video alike | seen: L 27.3, 29.7, W 13.9, 29.9.2 |
| status | 4 | made or answered on this device; whether it took place - by `Duration` > 0 | seen: L 29.7, W 29.9.2 (test calls); W 13.9 - every call |
| status | 6 | not answered on this device: no answer, declined, cancelled | seen: L 27.3, 29.7, W 29.9.2 |
| status | 9 | answered on another device of the account, `Duration` 0 | seen: L 27.x, 29.7 |

`desktop_info.initiator` (83, 85, 86) is seen on calls and own messages, its meaning was not checked.
Calls made from another device of the account may be missing. Viber writes a call once, when it ends,
with its duration; the time is when it was placed, for an answered incoming call - when it was answered.

## Reaction kinds

`Messages.PGIsLiked` of a like event (69), `Reactions.ReactionType` as text (83, 85, 86).

| Code | Meaning | Source |
| --- | --- | --- |
| 0 (69), empty (83) | taken back | binary |
| 1 | heart | seen: W 18.8-27.3 |
| 2 | laugh | seen: W 21.6-27.3 |
| 3 | surprise | seen: W 21.6-27.3 |
| 4 | sadness | seen: W 21.6-27.3 |
| 5 | anger | seen: W 21.6-27.3 |
| 6 | thumbs up (from Viber 25.9) | seen: W 25.9-27.3 |
| 7 (69), the emoji (83) | an emoji of one's choice (from Viber 25.9): the emoji in `SelfReaction` (69) or in `ReactionType` (83) | seen: W 25.9-27.3 |

The liked message keeps the counts: `MembersReactions` (JSON `{"<kind>": <count>}`, from Viber 21.6,
the key of kind 7 is the emoji), `PGLikeCount`.

## Info JSON

`Messages.Info` (69), `Events.Info` (83, 85, 86); keys seen in L 27.3, 29.7 and W 13.9-29.9.2.

| Key | Meaning |
| --- | --- |
| `fileInfo` | a file: `FileName`, `FileSize`, `FileExt`, `FileHash` (base64 MD5 of the file, finds a downloaded copy), `Duration`, `mediaInfo` |
| `ThumbnailInfo` | the preview of a picture |
| `quote` | a reply: `token` and `text` of the quoted message |
| `edit` | the message is an edit: `token` of the edited message (or of an earlier edit); the edited message is changed in place (new `Body`, `desktop_info.edit_token`) |
| `messageReactions` | counts of reactions |
| `pin` | a pin: `text`, `action` |
| `generalFwdInfo` | a forward (about 2021 and later): `num_forwards`, `orig_chat_type` (0 direct, 1 group, 4-6 community or channel), `orig_chat_id`; viberdb prints `forwarded` |
| `forwardPublicGroupContentData` | a forwarded post of a community |
| `desktop_info` | of the desktop client: `edit_token`, `hasForwardIndication` (whether the mark is shown, not a mark of a forward), `call_type`, `call_status`, `initiator`, `comments_count` |
| `fmtMsgContent` | the parts of a formatted message (83, 85, 86) |
| `audio_ptt`, `pttVersion` | a voice message: `bars_info`, `duration` |
| `URL`, `Title`, `Text` | the preview of a link |
| `Name`, `PhoneNumber` | a shared contact |
| `groupReferralInfo`, `inviteCommunityInfo`, `chatReferralInfo` | invitations to a group or community (`groupName`, `communityName`, `communityDescription`, `name`) |
| `custom_sticker_info` | a custom sticker: `package_id`, `sticker_id` |
| `pa_message_data` | a message of a bot (public account) |
| `utcOffsetSecs` | the time zone of the sender |

## Metadata types

`ChatsMetaData.Type`: 0 - the subscription of a community (`{"isSubscribed": ...}` from schema 35);
6, 7, 9, 10, 15, 17 - unknown (seen: W 13.9-27.3, L 27.3).
`ContactMetaData.Type` 2, 3, 4 and `EventsMetaData.Type` 3 - unknown.
`RecycleBin.Type`: 1 an avatar, 2 a preview, 3 a chat picture, 4 a background (from the triggers of
the schema).
