//! Synthetic Viber histories for the tests: the same contacts, chats, messages, edits and reactions in the
//! tables of each schema docs/en/schema.md describes - 69 (Viber 27.x: Events + Messages, reactions as
//! Events.Type 3), the older schemas of Viber 13.9-26.8 with the same tables of the history (spec 016), and
//! 83, 85, 86 (Viber 29.x: message fields in Events, reactions in Reactions).
//!
//! A new schema starts here (constitution VI): its tables, then the golden outputs of tests/golden.rs.
#![allow(dead_code, reason = "each test crate uses a part")]

use std::fmt::Write as _;

/// A schema of the account database (the last row of `Versions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schema {
    S13_4,
    S13_9,
    S17_7,
    S18,
    S40,
    S45,
    S48,
    S51,
    S52,
    S59,
    S60,
    S67,
    S69,
    S83,
    S85,
    S86,
}

impl Schema {
    pub const ALL: [Schema; 4] = [Schema::S69, Schema::S83, Schema::S85, Schema::S86];
    /// The schemas older than 69 that Viber 13.3-26.8 leave on Windows, Linux and macOS (docs/en/versions.md).
    pub const OLD: [Schema; 12] = [
        Schema::S13_4,
        Schema::S13_9,
        Schema::S17_7,
        Schema::S18,
        Schema::S40,
        Schema::S45,
        Schema::S48,
        Schema::S51,
        Schema::S52,
        Schema::S59,
        Schema::S60,
        Schema::S67,
    ];

    /// The place of the schema among the steps (`13.9.0.2` -> 13, as viberdb ranks it).
    pub fn number(self) -> i64 {
        match self {
            Schema::S13_4 | Schema::S13_9 => 13,
            Schema::S17_7 => 17,
            Schema::S18 => 18,
            Schema::S40 => 40,
            Schema::S45 => 45,
            Schema::S48 => 48,
            Schema::S51 => 51,
            Schema::S52 => 52,
            Schema::S59 => 59,
            Schema::S60 => 60,
            Schema::S67 => 67,
            Schema::S69 => 69,
            Schema::S83 => 83,
            Schema::S85 => 85,
            Schema::S86 => 86,
        }
    }

    /// The schema as `Versions` has it and `info` shows it.
    pub fn name(self) -> String {
        match self {
            Schema::S13_4 => "13.4.0.0".into(),
            Schema::S13_9 => "13.9.0.2".into(),
            Schema::S17_7 => "17.7.1.0".into(),
            s => s.number().to_string(),
        }
    }

    /// The Viber that wrote the database last (`Settings.ViberVersion`).
    pub fn viber_version(self) -> &'static str {
        match self {
            Schema::S13_4 => "13.3.1.22",
            Schema::S13_9 => "13.9.1.10",
            Schema::S17_7 => "18.2.0.2",
            Schema::S18 => "18.8.0.4",
            Schema::S40 => "21.6.0.2",
            Schema::S45 => "23.2.0.3",
            Schema::S48 => "23.9.0.4",
            Schema::S51 => "24.5.0.0",
            Schema::S52 => "24.9.0.3",
            Schema::S59 => "25.9.0.0",
            Schema::S60 => "26.0.0.0",
            Schema::S67 => "26.8.4.0",
            Schema::S69 => "27.3.0.2",
            Schema::S83 => "29.7.0.15",
            Schema::S85 => "29.9.2.0",
            Schema::S86 => "29.11.0.0",
        }
    }

    /// Viber 27.x and older: Events + Messages, reactions are events.
    pub fn is_27(self) -> bool {
        !matches!(self, Schema::S83 | Schema::S85 | Schema::S86)
    }

    /// Whether an encrypted database of this schema exists: a new profile is encrypted from Viber 21.6
    /// (schema 40); Viber 13.9 and 18.8 have no encryption.
    pub fn can_be_encrypted(self) -> bool {
        self.number() >= 40
    }

    /// A string schema (before the integer steps): `Versions` has the five columns of Viber 13.9.
    pub fn is_string(self) -> bool {
        matches!(self, Schema::S13_4 | Schema::S13_9 | Schema::S17_7)
    }

    /// The rows of `Versions`: an old profile went through the versions of the study one after another
    /// (Windows 13.9 -> 26.8, Linux 13.3 -> 24.9; 26.8.4 writes a row per step); 69 and newer as Viber 27.3
    /// and 29.x on a new profile.
    fn versions(self) -> Vec<String> {
        let chain = [18, 40, 48, 51, 59, 60, 61, 62, 63, 64, 65, 66, 67];
        let linux = ["13.4.0.0", "17.7.1.0", "40.0.0.0", "45.0.0.0", "52.0.0.0"];
        match self {
            Schema::S13_4 | Schema::S17_7 | Schema::S45 | Schema::S52 => {
                let last = linux.iter().position(|v| *v == format!("{}.0.0.0", self.name()) || *v == self.name());
                linux[..=last.unwrap_or(0)].iter().map(|v| (*v).to_string()).collect()
            }
            Schema::S69 => vec!["69.0.0.0".into()],
            Schema::S83 => vec!["69.0.0.0".into(), "83.0.0.0".into()],
            Schema::S85 => vec!["69.0.0.0".into(), "83.0.0.0".into(), "85.0.0.0".into()],
            Schema::S86 => ["69", "83", "85", "86"].iter().map(|n| format!("{n}.0.0.0")).collect(),
            old => std::iter::once("13.9.0.2".to_string())
                .chain(chain.iter().filter(|&&n| n <= old.number()).map(|n| format!("{n}.0.0.0")))
                .collect(),
        }
    }
}

/// The time of the first message, epoch ms (2025-12-06 05:46:40 UTC); one message a minute.
pub const T0: i64 = 1765000000000;

/// The owner's phone: contact 1.
pub const OWNER: &str = "+375000000001";

/// The md5 of the bytes "photo", as Viber keeps it in fileInfo.FileHash (base64).
pub const PHOTO_HASH: &str = "WuDByKUmC8e2ZI9vvRFcNQ==";
/// The md5 of the bytes "report!", as fileInfo.FileHash.
pub const REPORT_HASH: &str = "c0UmVJqlRW0HETnWHpC5wA==";

/// Contacts: id, Name, ClientName, Number. 3 has only a client name, 4 only a phone, 5 a name with the
/// Unicode isolation marks Viber puts around some names, 6 a name with "ё" and a phone of a real shape.
const CONTACTS: &str = "(1, 'Me', '', '+375000000001'), (2, 'Alice', '', '+375000000002'),
    (3, '', 'Bobby', '+375000000003'), (4, '', '', '+375000000004'),
    (5, char(8296) || 'Карл' || char(8297), '', '+375000000005'),
    (6, char(8296) || 'Пётр' || char(8297), 'Petya', '+375291234567')";

/// Chats: id, Name, Flags (bit 4: group). 10 Alice, 20 a group, 30 the contact without a name, 40 a group
/// without messages, 50 Bobby without messages, 60 a group without a name where one other member is left,
/// 70 Карл, 80 Пётр without messages.
const CHATS: &str = "(10, '', 0), (20, 'Family', 4), (30, '', 0), (40, 'Family trip', 4), (50, '', 0),
    (60, '', 4), (70, '', 0), (80, '', 0)";

const MEMBERS: &str = "(10, 1), (10, 2), (20, 1), (20, 2), (20, 3), (30, 1), (30, 4), (40, 1), (40, 2), (50, 1),
    (50, 3), (60, 1), (60, 3), (70, 1), (70, 5), (80, 1), (80, 6)";

/// A message: EventID, minute after T0, direction (1 outgoing), chat, author, token, type code (None:
/// no type), Body, Info, PayloadPath, ThumbnailPath.
pub struct Row {
    pub id: i64,
    pub minute: i64,
    pub outgoing: bool,
    pub chat: i64,
    pub contact: i64,
    pub token: i64,
    pub code: Option<i64>,
    pub body: &'static str,
    pub info: &'static str,
    pub payload: &'static str,
    pub thumbnail: &'static str,
    /// Messages.Flag (27.x), Events.MessageFlag (29.x)
    pub flag: i64,
}

/// A message of `(chat, author)`.
const fn row(id: i64, (chat, contact): (i64, i64), code: i64, body: &'static str, info: &'static str) -> Row {
    Row {
        id,
        minute: id,
        outgoing: contact == 1,
        chat,
        contact,
        token: 1000 + id,
        code: Some(code),
        body,
        info,
        payload: "",
        thumbnail: "",
        flag: 0,
    }
}

/// Every message code of docs/en/schema.md, replies, edits (one of a message in the history, one of a
/// message that is not), files found by name, by md5, by thumbnail only, and missing.
pub fn messages() -> Vec<Row> {
    vec![
        row(1, (10, 2), 1, "Привет", ""),
        row(2, (10, 1), 1, "hello\nsecond line", r#"{"quote": {"token": 1001, "text": "Привет"}}"#),
        row(3, (10, 2), 10, "", r#"{"Name": "Bob", "PhoneNumber": "+375000000003"}"#),
        row(4, (10, 2), 9, "", r#"{"URL": "https://example.org/a", "Title": "Example page", "Text": "a preview"}"#),
        Row {
            payload: "/elsewhere/photo.jpg",
            thumbnail: "/elsewhere/thumb-5.jpg",
            ..row(
                5,
                (10, 2),
                2,
                "look",
                r#"{"fileInfo": {"FileName": "photo.jpg", "FileSize": 5, "FileHash": "WuDByKUmC8e2ZI9vvRFcNQ=="}}"#,
            )
        },
        Row {
            payload: "/elsewhere/report.pdf",
            ..row(
                6,
                (10, 2),
                11,
                "",
                r#"{"fileInfo": {"FileName": "report.pdf", "FileSize": "7", "FileHash": "c0UmVJqlRW0HETnWHpC5wA=="}}"#,
            )
        },
        row(7, (10, 2), 66, "gone", ""),
        row(8, (10, 2), 99, "", ""),
        Row { code: None, ..row(9, (10, 2), 0, "no type", "") },
        // forwarded: the bit of the message flag (old forwards have only it)
        Row { flag: 0x80_0000, ..row(10, (20, 3), 1, "tab\there, \"quoted\"", "") },
        row(11, (20, 1), 4, "", ""),
        // forwarded: the key of Info
        row(12, (30, 4), 1, "yo", r#"{"generalFwdInfo": {"forwardCount": 1}}"#),
        // an edit of message 2: the original already has the new text, so the edit is left out
        row(13, (10, 1), 1, "hello!\nsecond line", r#"{"edit": {"token": 1002}}"#),
        // an edit of a message that is not in the history: kept, it is all there is
        row(14, (30, 4), 1, "yo!", r#"{"edit": {"token": 999}}"#),
        row(15, (30, 4), 72, "", ""),
        row(16, (20, 2), 77, "", ""),
        row(17, (10, 2), 80, "", r#"{"desktop_info": {"call_type": 1, "call_status": 2}}"#),
        row(18, (10, 1), 6, "ptt-1", r#"{"audio_ptt": {"duration": 3}}"#),
        row(19, (20, 1), 15, "", r#"{"pin": {"text": "Pinned plan", "action": "pin"}}"#),
        row(20, (70, 5), 8, "*bold* text", r#"{"fmtMsgContent": []}"#),
        row(21, (70, 1), 5, "", r#"{"Latitude": 53.9, "Longitude": 27.56}"#),
        Row {
            thumbnail: "/elsewhere/thumb-22.jpg",
            ..row(22, (70, 5), 3, "", r#"{"fileInfo": {"FileName": "clip.mp4"}}"#)
        },
        Row {
            payload: "/elsewhere/lost.zip",
            ..row(23, (70, 5), 11, "", r#"{"fileInfo": {"FileName": "lost.zip", "FileSize": 9}}"#)
        },
    ]
}

/// Reactions: id, minute, chat, author, token, token of the liked message.
pub const REACTIONS: [(i64, i64, i64, i64, i64, i64); 2] = [(51, 30, 10, 2, 2051, 1002), (52, 31, 20, 1, 2052, 1010)];

fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn code(c: Option<i64>) -> String {
    c.map_or_else(|| "null".to_string(), |c| c.to_string())
}

fn info(s: &str) -> String {
    if s.is_empty() { "null".to_string() } else { quote(s) }
}

/// The SQL that creates the history in the tables of `schema`.
pub fn sql(schema: Schema) -> String {
    // Viber 13.9 keeps Versions in five columns, step 18 leaves two
    let versions = if schema.is_string() {
        "create table Versions(VersionID INTEGER PRIMARY KEY AUTOINCREMENT, VersionNumber VARCHAR(20),
                               TimeStamp LONGINT NOT NULL, Status SMALLINT NOT NULL, Title VARCHAR(200));"
    } else {
        "create table Versions(VersionNumber TEXT, TimeStamp INT);"
    };
    let mut s = format!(
        "create table Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT);
         create table ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Flags INTEGER);
         create table ChatRelation(ChatID INTEGER, ContactID INTEGER);
         {versions}
         create table Settings(Title TEXT, Value TEXT);
         insert into Contact(ContactID, Name, ClientName, Number) values {CONTACTS};
         update Contact set MID = 'mid-' || ContactID;
         insert into ChatInfo values {CHATS};
         insert into ChatRelation values {MEMBERS};
         insert into Settings values ('ViberVersion', '{}');\n",
        schema.viber_version()
    );
    for (i, v) in schema.versions().iter().enumerate() {
        if schema.is_string() {
            let _ = writeln!(
                s,
                "insert into Versions(VersionNumber, TimeStamp, Status, Title) values ('{v}', {i}, 3, 'Default version');"
            );
        } else {
            let _ = writeln!(s, "insert into Versions values ('{v}', {i});");
        }
    }
    // the columns of Contact the steps 24 (ViberContact) and 63 (EncryptedNumber, VID) drop
    if schema.number() < 24 {
        s.push_str("alter table Contact add column ViberContact SMALLINT NOT NULL DEFAULT 0;\n");
        s.push_str("update Contact set ViberContact = 1 where Name <> '';\n");
    }
    if schema.number() < 63 {
        s.push_str("alter table Contact add column EncryptedNumber TEXT;\nalter table Contact add column VID TEXT;\n");
        s.push_str("update Contact set EncryptedNumber = 'enc-' || ContactID, VID = 'vid-' || ContactID where ContactID > 1;\n");
    }
    if schema.is_27() {
        tables_27(&mut s);
    } else {
        tables_29(&mut s, schema);
    }
    s
}

fn tables_27(s: &mut String) {
    s.push_str(
        "create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER, Direction INTEGER,
                             Type INTEGER, ChatID INTEGER, ContactID INTEGER, Token INTEGER);
         create table Messages(EventID INTEGER PRIMARY KEY, Type INTEGER, Body TEXT, Info TEXT, PayloadPath TEXT,
                               ThumbnailPath TEXT, Flag INTEGER DEFAULT 0);\n",
    );
    for m in messages() {
        let _ = writeln!(
            s,
            "insert into Events values ({}, {}, {}, 0, {}, {}, {});
             insert into Messages values ({}, {}, {}, {}, {}, {}, {});",
            m.id,
            T0 + m.minute * 60000,
            i64::from(m.outgoing),
            m.chat,
            m.contact,
            m.token,
            m.id,
            code(m.code),
            quote(m.body),
            info(m.info),
            quote(m.payload),
            quote(m.thumbnail),
            m.flag
        );
    }
    for (id, minute, chat, contact, token, liked) in REACTIONS {
        let _ = writeln!(
            s,
            "insert into Events values ({id}, {}, {}, 3, {chat}, {contact}, {token});
             insert into Messages values ({id}, null, '{liked}', null, '', '', 0);",
            T0 + minute * 60000,
            i64::from(contact == 1)
        );
    }
    // the call (message 17) as 27.x keeps it: Events.Type 1 and a row of Calls, no Messages row; the
    // number of the sticker (message 11) in Messages.StickerID
    s.push_str(
        "alter table Messages add column StickerID INTEGER;
         update Messages set StickerID = 40123 where EventID = 11;
         create table Calls(EventID INTEGER PRIMARY KEY, Type INTEGER, Duration INTEGER, Status INTEGER);
         update Events set Type = 1 where EventID = 17;
         delete from Messages where EventID = 17;
         insert into Calls values (17, 1, 0, 2);\n",
    );
}

fn tables_29(s: &mut String, schema: Schema) {
    // 85 and 86 have the tables of 83; the column 85 adds is not read by viberdb
    let extra = if matches!(schema, Schema::S85 | Schema::S86) { ", ClientFlag INTEGER DEFAULT 0" } else { "" };
    let _ = writeln!(
        s,
        "create table Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp INTEGER NOT NULL,
                             Direction INTEGER NOT NULL, ChatID INTEGER, ContactID INTEGER, Token INTEGER NOT NULL,
                             MessageType INTEGER, Body TEXT, Info TEXT, PayloadPath TEXT, ThumbnailPath TEXT,
                             MessageFlag INTEGER DEFAULT 0{extra});
         create table Reactions(ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, ChatID INTEGER NOT NULL,
                                MessageToken INTEGER NOT NULL, ContactID INTEGER, ReactionType TEXT NOT NULL,
                                TimeStamp INTEGER NOT NULL, Token INTEGER NOT NULL DEFAULT 0);"
    );
    for m in messages() {
        let _ = writeln!(
            s,
            "insert into Events(EventID, TimeStamp, Direction, ChatID, ContactID, Token, MessageType, Body, Info,
                                PayloadPath, ThumbnailPath, MessageFlag)
             values ({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {});",
            m.id,
            T0 + m.minute * 60000,
            i64::from(m.outgoing),
            m.chat,
            m.contact,
            m.token,
            code(m.code),
            quote(m.body),
            info(m.info),
            quote(m.payload),
            quote(m.thumbnail),
            m.flag
        );
    }
    for (id, minute, chat, contact, token, liked) in REACTIONS {
        let _ = writeln!(
            s,
            "insert into Reactions values ({id}, {chat}, {liked}, {contact}, 'like', {}, {token});",
            T0 + minute * 60000
        );
    }
    // the number of the sticker (message 11) where 29.x keeps it
    s.push_str("update Events set Body = '40123' where EventID = 11;\n");
}

/// A plain (decrypted) database of `schema` at `path`.
pub fn write(path: &std::path::Path, schema: Schema) {
    rusqlite::Connection::open(path).unwrap().execute_batch(&sql(schema)).unwrap();
}

/// What the query samples of docs/en/queries.md read beyond the columns viberdb needs, in the tables of
/// `schema` (spec 014 FR-005): the roles of members, the call (message 17) as each schema keeps it, the
/// likes of 69 with their kinds and `LikeRelation`, the kinds of `Reactions`, and one more reaction, of the
/// owner to message 2. Only the samples read it, so the golden outputs of the commands stay.
pub fn samples_sql(schema: Schema) -> String {
    let roles = "alter table ChatRelation add column PGRole INTEGER;
         update ChatRelation set PGRole = case when ChatID = 20 and ContactID = 1 then 2 else 1 end;";
    let like_time = T0 + 32 * 60000;
    if schema.is_27() {
        format!(
            "{roles}
             update Calls set Type = 0, Duration = 42, Status = 4 where EventID = 17;
             alter table Messages add column PGIsLiked INTEGER;
             create table LikeRelation(MessageToken INTEGER NOT NULL, LikeEventID INTEGER NOT NULL);
             insert into Events values (53, {like_time}, 1, 3, 10, 1, 2053);
             insert into Messages(EventID, Type, Body) values (53, 0, '1002');
             insert into LikeRelation select cast(Body as integer), EventID from Messages
                 where EventID in (select EventID from Events where Type = 3);
             update Messages set Type = 0, PGIsLiked = case EventID when 51 then 1 when 52 then 6 else 2 end
                 where EventID in (51, 52, 53);"
        )
    } else {
        format!(
            "{roles}
             alter table Events add column Duration INTEGER DEFAULT 0;
             update Events set Duration = 42, Info = '{{\"desktop_info\": {{\"call_type\": 0, \"call_status\": 4}}}}'
                 where EventID = 17;
             update Reactions set ReactionType = case ReactionID when 51 then '1' else '6' end;
             insert into Reactions values (53, 10, 1002, 1, '2', {like_time}, 2053);"
        )
    }
}
