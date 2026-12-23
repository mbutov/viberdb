//! Codes of Viber: message types, event types, flags (docs/en/schema.md).

/// Events.Type (27.x) of a message.
pub const EVENT_MESSAGE: i64 = 0;
/// Events.Type (27.x) of a reaction (like); `Messages.Body` is the token of the liked message.
pub const EVENT_REACTION: i64 = 3;

/// A pin: Viber keeps pins when it cleans communities.
pub const PIN: i64 = 15;
/// A message deleted for everyone: the row stays, Body and Info are cleared.
pub const DELETED_FOR_EVERYONE: i64 = 72;
/// Group service messages: a member added (66), several members added (67), a member removed by an
/// admin (69), a member left (77); `Body` names the members by their MID. 66 is not a deleted message
/// (spec 014 Edge Cases, 008 FR-009).
pub const SERVICE: [i64; 4] = [66, 67, 69, 77];
/// A call record (29.x).
pub const CALL: i64 = 80;

/// The key of Info that marks a forwarded message (the number of forwards, the source chat).
pub const FORWARD_INFO: &str = "generalFwdInfo";
/// The bit of the message flag (Messages.Flag, Events.MessageFlag) of a forwarded message: incoming ones,
/// and the only mark of forwards older than `FORWARD_INFO` (spec 005 FR-020).
pub const FORWARDED_FLAG: i64 = 0x80_0000;
/// The bit of the client flag (ClientFlag) of an own forwarded message (seen in 29.9.2).
pub const FORWARDED_CLIENT_FLAG: i64 = 4;

/// ChatInfo.Flags: the bit of a group.
pub const GROUP_FLAG: i64 = 4;
/// ChatInfo.PGType of a community or channel.
pub const COMMUNITY: i64 = 3;

/// The names of `message_type`, then `typeN` and `unknown`: what `search --type` takes.
pub const TYPE_NAMES: [&str; 16] = [
    "text",
    "photo",
    "video",
    "sticker",
    "location",
    "voice",
    "formatted",
    "link",
    "contact",
    "file",
    "pin",
    "deleted",
    "service",
    "call",
    "typeN",
    "unknown",
];

/// Message codes by the names of `type` (`search --type`): known names, `typeN` for a code without a
/// name, `unknown` for a message without a code.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TypeSet {
    pub codes: Vec<i64>,
    pub unknown: bool,
}

impl TypeSet {
    /// Adds the codes of a name; false for a name that is not a type of a message.
    pub fn add(&mut self, name: &str) -> bool {
        if name == "unknown" {
            self.unknown = true;
            return true;
        }
        if let Some(n) = name.strip_prefix("type").and_then(|n| n.parse::<i64>().ok())
            && message_type(n).is_none()
        {
            self.codes.push(n);
            return true;
        }
        let codes: Vec<i64> = (0..=CODES_UP_TO).filter(|&c| message_type(c) == Some(name)).collect();
        self.codes.extend(&codes);
        !codes.is_empty()
    }
}

/// The highest code `message_type` names.
const CODES_UP_TO: i64 = 100;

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
        DELETED_FOR_EVERYONE => "deleted",
        CALL => "call",
        _ if SERVICE.contains(&code) => "service",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_names_to_codes() {
        let mut t = TypeSet::default();
        assert!(t.add("voice") && t.add("deleted") && t.add("type99") && t.add("unknown"));
        assert_eq!(t, TypeSet { codes: vec![6, 7, 72, 99], unknown: true });
        assert!(!t.add("reaction") && !t.add("bogus") && !t.add("type2"), "type2 is photo");
    }

    #[test]
    fn group_service_messages_are_not_deleted_ones() {
        for code in SERVICE {
            assert_eq!(message_type(code), Some("service"), "{code}");
        }
        let mut t = TypeSet::default();
        assert!(t.add("deleted"));
        assert_eq!(t.codes, [DELETED_FOR_EVERYONE]);
        assert_eq!(message_type(65), None, "65 is not known");
    }
}
