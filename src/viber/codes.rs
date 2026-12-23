//! Codes of Viber: message types, event types, flags (docs/en/schema.md).

/// Events.Type (27.x) of a message.
pub const EVENT_MESSAGE: i64 = 0;
/// Events.Type (27.x) of a reaction (like); `Messages.Body` is the token of the liked message.
pub const EVENT_REACTION: i64 = 3;

/// A pin: Viber keeps pins when it cleans communities.
pub const PIN: i64 = 15;
/// A message deleted by a community admin.
pub const DELETED_BY_ADMIN: i64 = 66;
/// A message deleted for everyone: the row stays, Body and Info are cleared.
pub const DELETED_FOR_EVERYONE: i64 = 72;
/// A call record (29.x).
pub const CALL: i64 = 80;

/// ChatInfo.Flags: the bit of a group.
pub const GROUP_FLAG: i64 = 4;
/// ChatInfo.PGType of a community or channel.
pub const COMMUNITY: i64 = 3;

/// Messages.Type in Viber 27.x (Events.Type = 0), Events.MessageType in Viber 29.x.
pub fn message_type(code: i64) -> Option<&'static str> {
    Some(match code {
        1 => "text",
        2 => "photo",
        3 => "video",
        4 => "sticker",
        5 => "location",
        6 | 7 => "voice",
        8 => "formatted",
        9 => "link",
        10 => "contact",
        11 => "file",
        PIN => "pin",
        DELETED_BY_ADMIN | DELETED_FOR_EVERYONE => "deleted",
        77 => "service",
        CALL => "call",
        _ => return None,
    })
}
