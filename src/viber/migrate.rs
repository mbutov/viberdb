//! The history of a backup copy from the database schema of Viber 27.x (69) to that of Viber 29.x (83)
//! (spec 002 FR-025, FR-026, research R10). The change of the tables was worked out from Viber 29.7 and
//! is written here anew in our own words and queries (spec 014 FR-010): one Events table with the fields
//! of Messages, calls as messages of code 80, likes as one row of Reactions per person and message.
//! Only the tables of the history change; settings and chat metadata are left as they are.

use rusqlite::Connection;

use crate::base::error::Result;

/// Columns of Events the translation reads, with the type a missing one gets (trimmed databases).
const EVENT_COLUMNS: [(&str, &str); 5] = [
    ("ContactLongitude", "INTEGER DEFAULT 0"),
    ("ContactLatitude", "INTEGER DEFAULT 0"),
    ("Flags", "INTEGER DEFAULT 0"),
    ("SortOrder", "INTEGER DEFAULT 0"),
    ("Seq", "INTEGER DEFAULT 0"),
];
/// Columns of Messages the translation reads.
const MESSAGE_COLUMNS: [&str; 22] = [
    "Type",
    "Status",
    "Body",
    "Subject",
    "StickerID",
    "PttID",
    "Flag",
    "ClientFlag",
    "PayloadPath",
    "ThumbnailPath",
    "Duration",
    "PGMessageId",
    "PGIsLiked",
    "PGLikeCount",
    "Info",
    "AppId",
    "FollowersLikeCount",
    "AdminsReactions",
    "MembersReactions",
    "PrevReaction",
    "SelfReaction",
    "PrevSelfReaction",
];

/// The history tables of schema 83: our translation, not the text of Viber.
const TRANSLATE: &str = r#"
-- formatted messages (code 8) keep their JSON list under fmtMsgContent
UPDATE Messages SET Info = '{"fmtMsgContent":' || Info || '}'
 WHERE Type = 8 AND coalesce(Info, '') <> '' AND Info LIKE '[%';

-- rich messages of public accounts (code 2): a local thumbnail value is replaced by the media
UPDATE Messages SET Info = json_set(Info, '$.pa_message_data.thumbnail', json_extract(Info, '$.pa_message_data.media'))
 WHERE Type = 2 AND json_valid(Info) AND json_extract(Info, '$.pa_message_data.media') IS NOT NULL
   AND json_extract(Info, '$.pa_message_data.thumbnail') NOT LIKE 'http%';
UPDATE Messages SET Info = json_set(Info, '$.ThumbnailURL', json_extract(Info, '$.pa_message_data.media'))
 WHERE Type = 2 AND json_valid(Info) AND json_extract(Info, '$.pa_message_data.media') IS NOT NULL
   AND json_extract(Info, '$.ThumbnailURL') NOT LIKE 'http%';

-- transfers are kept only for media messages
DELETE FROM DownloadFile WHERE EventID IS NULL OR EventID NOT IN
  (SELECT EventID FROM Messages WHERE Type IN (2, 3, 6, 7, 11, 13, 14) AND Status <> 135);
DELETE FROM UploadFile WHERE EventID IS NULL OR EventID NOT IN
  (SELECT EventID FROM Messages WHERE Type IN (2, 3, 6, 7, 11, 13, 14) AND Status <> 135);

CREATE TABLE vdb_events83 (
  EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp LONGINT NOT NULL, Direction UNSIGNED INTEGER NOT NULL,
  ContactLongitude SIGNED LONG DEFAULT 0, ContactLatitude SIGNED LONG DEFAULT 0, ChatID INTEGER, ContactID INTEGER,
  Flags INTEGER DEFAULT 0, Token UNSIGNED LONG NOT NULL, SortOrder UNSIGNED LONG NOT NULL DEFAULT 0,
  Seq INTEGER NOT NULL DEFAULT 0, MessageType UNSIGNED INTEGER, MessageStatus INTEGER, Body VARCHAR(5000),
  MessageFlag UNSIGNED INTEGER DEFAULT 0, ClientFlag UNSIGNED INTEGER DEFAULT 0, PayloadPath VARCHAR(1000),
  ThumbnailPath VARCHAR(100), Duration SIGNED DEFAULT 0, PGMessageId UNSIGNED LONG DEFAULT 0, PGIsLiked INTEGER,
  PGLikeCount INTEGER, Info VARCHAR(7000), AppId INTEGER DEFAULT 0, FollowersLikeCount UNSIGNED INTEGER DEFAULT 0,
  AdminsReactions VARCHAR(1000), MembersReactions VARCHAR(1000), PrevReaction INTEGER, SelfReaction VARCHAR(10),
  PrevSelfReaction VARCHAR(10));

CREATE TABLE IF NOT EXISTS Reactions (
  ReactionID INTEGER PRIMARY KEY AUTOINCREMENT, ChatID INTEGER NOT NULL, MessageToken UNSIGNED LONG NOT NULL,
  ContactID INTEGER, ReactionType VARCHAR(10) NOT NULL,
  TimeStamp LONGINT NOT NULL, Seq INTEGER NOT NULL DEFAULT 0, Token UNSIGNED LONG NOT NULL DEFAULT 0,
  Status INTEGER NOT NULL DEFAULT 0, PrevReactionType VARCHAR(10) NOT NULL DEFAULT '',
  SentReactionType VARCHAR(10) NOT NULL DEFAULT '', SentToken UNSIGNED LONG NOT NULL DEFAULT 0,
  UNIQUE (ChatID, MessageToken, ContactID));

-- likes (events of type 3 with LikeRelation): one reaction per chat, message and person, the newest like
-- wins (one being sent first; by token when all tokens of the group come from the server, else by time)
WITH likes AS (
  SELECT e.ChatID AS chat, l.MessageToken AS target, e.EventID AS id, coalesce(e.ContactID, 0) AS who,
         e.TimeStamp AS ts, e.Seq AS seq, e.Token AS tok, m.Status AS st, coalesce(m.PGIsLiked, 0) AS kind,
         coalesce(m.SelfReaction, '') AS emoji, coalesce(m.PrevReaction, 0) AS prev_kind,
         coalesce(m.PrevSelfReaction, '') AS prev_emoji
    FROM LikeRelation l JOIN Events e ON e.EventID = l.LikeEventID LEFT JOIN Messages m ON m.EventID = e.EventID
   WHERE e.Type = 3 AND e.ChatID IS NOT NULL AND e.TimeStamp IS NOT NULL AND e.Direction IS NOT NULL
     AND e.Token IS NOT NULL AND e.SortOrder IS NOT NULL AND e.Seq IS NOT NULL
), groups AS (
  SELECT *, min(tok = 1 OR tok > 4294967295) OVER (PARTITION BY chat, target, who) AS by_token FROM likes
), ranked AS (
  SELECT *, row_number() OVER (PARTITION BY chat, target, who
              ORDER BY coalesce(st, 0) = 128 DESC, CASE WHEN by_token THEN tok ELSE ts END DESC, id DESC) AS n
    FROM groups
)
INSERT OR IGNORE INTO Reactions (ChatID, MessageToken, ContactID, ReactionType, TimeStamp, Seq, Token, Status,
                                 PrevReactionType)
SELECT chat, target, who,
       CASE kind WHEN 0 THEN '' WHEN 7 THEN emoji ELSE CAST(kind AS TEXT) END, ts, seq,
       CASE WHEN tok = 1 OR tok > 4294967295 THEN tok ELSE 0 END,
       CASE WHEN st IN (128, 132) THEN 132 ELSE coalesce(st, 0) END,
       CASE prev_kind WHEN 0 THEN '' WHEN 7 THEN prev_emoji ELSE CAST(prev_kind AS TEXT) END
  FROM ranked WHERE n = 1;

-- calls (type 1) become messages of code 80; kind and outcome go into Info.desktop_info
INSERT OR IGNORE INTO vdb_events83 (EventID, TimeStamp, Direction, ContactLongitude, ContactLatitude, ChatID,
  ContactID, Flags, Token, SortOrder, Seq, MessageType, MessageStatus, MessageFlag, ClientFlag, Duration, PGMessageId,
  PGIsLiked, PGLikeCount, Info, AppId, FollowersLikeCount, PrevReaction)
SELECT e.EventID, e.TimeStamp, e.Direction, e.ContactLongitude, e.ContactLatitude, e.ChatID, e.ContactID, e.Flags,
       e.Token, e.SortOrder, e.Seq, 80, 0, 0, 0, c.Duration, 0, 0, 0,
       json_object('desktop_info', json_object('call_type', coalesce(c.Type, 0), 'call_status', coalesce(c.Status, 0))),
       0, 0, 0
  FROM Events e JOIN Calls c ON c.EventID = e.EventID WHERE e.Type = 1;
INSERT OR IGNORE INTO vdb_events83 (EventID, TimeStamp, Direction, ContactLongitude, ContactLatitude, ChatID,
  ContactID, Flags, Token, SortOrder, Seq, MessageType, MessageStatus, Body, MessageFlag, ClientFlag, PayloadPath,
  ThumbnailPath, Duration, PGMessageId, PGIsLiked, PGLikeCount, Info, AppId, FollowersLikeCount, AdminsReactions,
  MembersReactions, PrevReaction, SelfReaction, PrevSelfReaction)
SELECT e.EventID, e.TimeStamp, e.Direction, e.ContactLongitude, e.ContactLatitude, e.ChatID, e.ContactID, e.Flags,
       e.Token, e.SortOrder, e.Seq, 80, 0,
       CASE WHEN m.Type = 4 AND coalesce(m.StickerID, 0) > 0 THEN CAST(m.StickerID AS TEXT)
            WHEN m.Type = 6 THEN coalesce(nullif(m.Body, ''), m.PttID)
            ELSE coalesce(nullif(m.Body, ''), nullif(m.Subject, ''), m.Body) END,
       0, 0, m.PayloadPath, m.ThumbnailPath, m.Duration, 0, 0, 0,
       json_object('desktop_info', json_object('call_type', 0, 'call_status', 0)), 0, 0, m.AdminsReactions,
       m.MembersReactions, 0, m.SelfReaction, m.PrevSelfReaction
  FROM Events e JOIN Messages m ON m.EventID = e.EventID WHERE e.Type = 1;
INSERT OR IGNORE INTO vdb_events83 (EventID, TimeStamp, Direction, ContactLongitude, ContactLatitude, ChatID,
  ContactID, Flags, Token, SortOrder, Seq, MessageType, MessageStatus, MessageFlag, ClientFlag, PGMessageId,
  PGIsLiked, PGLikeCount, Info, AppId, FollowersLikeCount, PrevReaction)
SELECT e.EventID, e.TimeStamp, e.Direction, e.ContactLongitude, e.ContactLatitude, e.ChatID, e.ContactID, e.Flags,
       e.Token, e.SortOrder, e.Seq, 80, 0, 0, 0, 0, 0, 0,
       json_object('desktop_info', json_object('call_type', 0, 'call_status', 0)), 0, 0, 0
  FROM Events e WHERE e.Type = 1;

-- messages (type 0): Body takes the sticker number, the id of a voice message or the subject
INSERT OR IGNORE INTO vdb_events83 (EventID, TimeStamp, Direction, ContactLongitude, ContactLatitude, ChatID,
  ContactID, Flags, Token, SortOrder, Seq, MessageType, MessageStatus, Body, MessageFlag, ClientFlag, PayloadPath,
  ThumbnailPath, Duration, PGMessageId, PGIsLiked, PGLikeCount, Info, AppId, FollowersLikeCount, AdminsReactions,
  MembersReactions, PrevReaction, SelfReaction, PrevSelfReaction)
SELECT e.EventID, e.TimeStamp, e.Direction, e.ContactLongitude, e.ContactLatitude, e.ChatID, e.ContactID, e.Flags,
       e.Token, e.SortOrder, e.Seq, m.Type, m.Status,
       CASE WHEN m.Type = 4 AND coalesce(m.StickerID, 0) > 0 THEN CAST(m.StickerID AS TEXT)
            WHEN m.Type = 6 THEN coalesce(nullif(m.Body, ''), m.PttID)
            ELSE coalesce(nullif(m.Body, ''), nullif(m.Subject, ''), m.Body) END,
       m.Flag, m.ClientFlag, m.PayloadPath, m.ThumbnailPath, m.Duration, m.PGMessageId, m.PGIsLiked, m.PGLikeCount,
       m.Info, m.AppId, m.FollowersLikeCount, m.AdminsReactions, m.MembersReactions, m.PrevReaction, m.SelfReaction,
       m.PrevSelfReaction
  FROM Events e JOIN Messages m ON m.EventID = e.EventID WHERE e.Type = 0;
INSERT OR IGNORE INTO vdb_events83 (EventID, TimeStamp, Direction, ContactLongitude, ContactLatitude, ChatID,
  ContactID, Flags, Token, SortOrder, Seq)
SELECT e.EventID, e.TimeStamp, e.Direction, e.ContactLongitude, e.ContactLatitude, e.ChatID, e.ContactID, e.Flags,
       e.Token, e.SortOrder, e.Seq
  FROM Events e WHERE e.Type = 0;

-- what did not become a row of the new table goes, with what belongs to it; calls keep no transfers
DELETE FROM EventsMetaData WHERE EventID NOT IN (SELECT EventID FROM vdb_events83);
DELETE FROM Reminders WHERE EventID NOT IN (SELECT EventID FROM vdb_events83)
                         OR EventID IN (SELECT EventID FROM vdb_events83 WHERE MessageType = 80);
DELETE FROM DownloadFile WHERE EventID IS NULL OR EventID NOT IN (SELECT EventID FROM vdb_events83)
                            OR EventID IN (SELECT EventID FROM vdb_events83 WHERE MessageType = 80);
DELETE FROM UploadFile WHERE EventID IS NULL OR EventID NOT IN (SELECT EventID FROM vdb_events83)
                          OR EventID IN (SELECT EventID FROM vdb_events83 WHERE MessageType = 80);

DROP TABLE LikeRelation;
DROP TABLE Messages;
DROP TABLE Calls;
UPDATE sqlite_sequence SET seq = max(seq, coalesce((SELECT seq FROM sqlite_sequence WHERE name = 'Events'), 0))
 WHERE name = 'vdb_events83';
DROP TABLE Events;
ALTER TABLE vdb_events83 RENAME TO Events;
-- the indexes went with the old table: without them each query of one chat reads the whole history. Those of
-- Viber (its names, so a history that has them already gets no second ones) that the queries of viberdb use
CREATE INDEX IF NOT EXISTS Events_Token_Index ON Events (Token);
CREATE INDEX IF NOT EXISTS Events_ChatID_SortOrder_TimeStamp_Index ON Events (ChatID, SortOrder DESC, TimeStamp DESC);
"#;

/// A row of Versions for each step after the schema of the database up to 83, as Viber writes them.
fn steps_after(from: i64) -> String {
    format!(
        "WITH RECURSIVE step(n) AS (SELECT {from} UNION ALL SELECT n + 1 FROM step WHERE n < 83)
         INSERT INTO Versions (VersionNumber, TimeStamp)
         SELECT n || '.0.0.0', CAST(strftime('%s', 'now') AS INTEGER) FROM step;"
    )
}

/// Viber 13.9 keeps Versions in five columns (an id, the number, the time, a status, a title), from step 18
/// in two: the number and the time are kept, the rest goes, as in Viber's step 18.
const VERSIONS_IN_TWO_COLUMNS: &str = "
CREATE TABLE vdb_versions (VersionNumber VARCHAR(20), TimeStamp LONGINT DEFAULT 0);
INSERT INTO vdb_versions (VersionNumber, TimeStamp) SELECT VersionNumber, TimeStamp FROM Versions ORDER BY rowid;
DROP TABLE Versions;
ALTER TABLE vdb_versions RENAME TO Versions;";

fn columns(con: &Connection, table: &str) -> Result<Vec<String>> {
    let mut st = con.prepare(&format!("pragma main.table_info(\"{table}\")"))?;
    let names = st.query_map([], |r| r.get::<_, String>(1))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(names)
}

/// What the translation reads and a trimmed database may lack: side tables and columns, created empty.
fn complete(con: &Connection) -> Result<()> {
    con.execute_batch(
        "CREATE TABLE IF NOT EXISTS Calls (EventID INTEGER, Type INTEGER, Status INTEGER, Duration INTEGER);
         CREATE TABLE IF NOT EXISTS LikeRelation (LikeEventID INTEGER, MessageToken INTEGER);
         CREATE TABLE IF NOT EXISTS EventsMetaData (EventID INTEGER);
         CREATE TABLE IF NOT EXISTS Reminders (EventID INTEGER);
         CREATE TABLE IF NOT EXISTS DownloadFile (EventID INTEGER);
         CREATE TABLE IF NOT EXISTS UploadFile (EventID INTEGER);
         CREATE TABLE IF NOT EXISTS Versions (VersionNumber TEXT, TimeStamp INTEGER);",
    )?;
    if columns(con, "Versions")?.iter().any(|c| c == "Status") {
        con.execute_batch(VERSIONS_IN_TWO_COLUMNS)?;
    }
    let have = columns(con, "Events")?;
    for (c, ty) in EVENT_COLUMNS {
        if !have.iter().any(|h| h == c) {
            con.execute_batch(&format!("ALTER TABLE Events ADD COLUMN {c} {ty}"))?;
        }
    }
    let have = columns(con, "Messages")?;
    for c in MESSAGE_COLUMNS {
        if !have.iter().any(|h| h == c) {
            con.execute_batch(&format!("ALTER TABLE Messages ADD COLUMN {c}"))?;
        }
    }
    Ok(())
}

/// Translates the main database of `con` from schema 69, or an older one of the same tables (13.9.0.2 up to
/// 69, spec 016 FR-005), into schema 83 in one transaction. Viber's own steps before 69 also fix data and
/// delete rows; the translation leaves the data as it is, so a backup keeps what those steps would drop. Views and
/// triggers go first: they name the tables that are replaced. Foreign keys are off, as Viber has them:
/// the bundled SQLite turns them on, and with them dropping Events would fail on the transfers that
/// refer to it (or delete the metadata that cascades).
pub fn to_83(con: &Connection) -> Result<()> {
    con.execute_batch("PRAGMA foreign_keys = OFF")?;
    let objects: Vec<(String, String)> = {
        let mut st = con.prepare("select type, name from main.sqlite_master where type in ('view', 'trigger')")?;
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?
    };
    con.execute_batch("BEGIN")?;
    let done = (|| -> Result<()> {
        for (kind, name) in &objects {
            con.execute_batch(&format!("DROP {kind} main.\"{}\"", name.replace('"', "\"\"")))?;
        }
        let from = super::schema::version(con, "main").map_or(70, |v| (v + 1).max(18));
        complete(con)?;
        con.execute_batch(TRANSLATE)?;
        con.execute_batch(&steps_after(from))?;
        Ok(())
    })();
    match done {
        Ok(()) => Ok(con.execute_batch("COMMIT")?),
        Err(e) => {
            let _ = con.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::history::{Data, Query};
    use serde_json::Value;

    /// A database in schema 69 with the cases the translation must get right: text, a sticker, a voice
    /// message with its id only in PttID, a subject instead of the text, a formatted message, a call with
    /// and without a row of Calls, likes (two of one person, one being sent with an emoji, one without a
    /// chat), an event of another kind, a row without a time, transfers of messages that are not media.
    pub const SCHEMA_69: &str = "
        CREATE TABLE Contact(ContactID INTEGER PRIMARY KEY, Name TEXT, ClientName TEXT, Number TEXT, MID TEXT);
        CREATE TABLE ChatInfo(ChatID INTEGER PRIMARY KEY, Name TEXT, Token INTEGER, Flags INTEGER, PGType INTEGER);
        CREATE TABLE ChatRelation(ChatID INTEGER, ContactID INTEGER, PGRole INTEGER);
        CREATE TABLE Events(EventID INTEGER PRIMARY KEY AUTOINCREMENT, TimeStamp LONGINT, Direction INTEGER,
            Type INTEGER, ChatID INTEGER, ContactID INTEGER, Token INTEGER, ContactLongitude INTEGER DEFAULT 0,
            ContactLatitude INTEGER DEFAULT 0, Flags INTEGER DEFAULT 0, SortOrder INTEGER DEFAULT 0,
            Seq INTEGER DEFAULT 0, IsRead INTEGER, IsSessionLifeTime INTEGER);
        CREATE TABLE Messages(EventID INTEGER PRIMARY KEY, Type INTEGER, Status INTEGER, Body TEXT, Subject TEXT,
            StickerID INTEGER, PttID TEXT, PttStatus INTEGER, Flag INTEGER, ClientFlag INTEGER, PayloadPath TEXT,
            ThumbnailPath TEXT, Duration INTEGER, PGMessageId INTEGER, PGIsLiked INTEGER, PGLikeCount INTEGER,
            Info TEXT, AppId INTEGER, FollowersLikeCount INTEGER, AdminsReactions TEXT, MembersReactions TEXT,
            PrevReaction INTEGER, SelfReaction TEXT, PrevSelfReaction TEXT);
        CREATE TABLE Calls(EventID INTEGER PRIMARY KEY REFERENCES Events (EventID), Type INTEGER, Status INTEGER,
            Duration INTEGER);
        CREATE TABLE LikeRelation(LikeEventID INTEGER REFERENCES Events (EventID) ON DELETE CASCADE,
            MessageToken INTEGER);
        CREATE TABLE EventsMetaData(EventID INTEGER REFERENCES Events (EventID) ON DELETE CASCADE, Type INTEGER,
            Value TEXT);
        CREATE TABLE Reminders(EventID INTEGER REFERENCES Events (EventID));
        CREATE TABLE DownloadFile(EventID INTEGER REFERENCES Events (EventID), Path TEXT);
        CREATE TABLE UploadFile(EventID INTEGER, Path TEXT);
        CREATE TABLE Versions(VersionNumber TEXT, TimeStamp INTEGER);
        CREATE TABLE Settings(Title TEXT, Value TEXT);
        CREATE VIEW MessageInfo AS SELECT * FROM Events e JOIN Messages m ON m.EventID = e.EventID;
        CREATE TRIGGER remove_event AFTER DELETE ON Events BEGIN DELETE FROM Messages WHERE EventID = old.EventID; END;
        INSERT INTO Versions VALUES ('69.0.0.0', 1);
        INSERT INTO Settings VALUES ('ViberVersion', '27.3.0.2');
        INSERT INTO Contact VALUES (1, 'Me', '', '+375000000001', 'mid-me'), (2, 'Alice', '', '+375000000002', 'mid-a');
        INSERT INTO ChatInfo VALUES (10, '', NULL, 0, 255);
        INSERT INTO ChatRelation VALUES (10, 1, 1), (10, 2, 1);
        INSERT INTO Events(EventID, TimeStamp, Direction, Type, ChatID, ContactID, Token) VALUES
            (1, 1765000000000, 0, 0, 10, 2, 101), (2, 1765000060000, 0, 0, 10, 2, 102),
            (3, 1765000120000, 0, 0, 10, 2, 103), (4, 1765000180000, 1, 0, 10, 1, 104),
            (5, 1765000240000, 0, 0, 10, 2, 105), (6, 1765000300000, 0, 1, 10, 2, 106),
            (7, 1765000360000, 0, 1, 10, 2, 107), (8, 1765000420000, 0, 3, 10, 2, 5000000001),
            (9, 1765000480000, 0, 3, 10, 2, 5000000002), (10, 1765000490000, 1, 3, 10, 1, 33),
            (11, 1765000500000, 0, 3, NULL, 2, 5000000003), (12, 1765000510000, 0, 5, 10, 2, 112),
            (13, NULL, 0, 0, 10, 2, 113), (14, 1765000520000, 0, 0, 10, 2, 114);
        INSERT INTO Messages(EventID, Type, Status, Body, Subject, StickerID, PttID, Info, PGIsLiked, SelfReaction)
        VALUES
            (1, 1, 2, 'hi', NULL, NULL, NULL, NULL, NULL, NULL),
            (2, 4, 2, NULL, NULL, 321, NULL, NULL, NULL, NULL),
            (3, 6, 2, '', NULL, NULL, 'ptt-id', NULL, NULL, NULL),
            (4, 1, 2, '', 'the subject', NULL, NULL, NULL, NULL, NULL),
            (5, 8, 2, 'bold', NULL, NULL, NULL, '[{\"type\":\"b\"}]', NULL, NULL),
            (8, NULL, 2, '101', NULL, NULL, NULL, NULL, 1, NULL),
            (9, NULL, 2, '101', NULL, NULL, NULL, NULL, 2, NULL),
            (10, NULL, 128, '101', NULL, NULL, NULL, NULL, 7, 'e'),
            (11, NULL, 2, '101', NULL, NULL, NULL, NULL, 1, NULL),
            (12, 1, 2, 'other kind', NULL, NULL, NULL, NULL, NULL, NULL),
            (13, 1, 2, 'no time', NULL, NULL, NULL, NULL, NULL, NULL),
            (14, 2, 2, '', NULL, NULL, NULL, NULL, NULL, NULL);
        INSERT INTO Calls VALUES (6, 0, 6, 15);
        INSERT INTO LikeRelation VALUES (8, 101), (9, 101), (10, 101), (11, 101);
        INSERT INTO DownloadFile VALUES (1, 'text has no transfer'), (2, 'sticker has none either'), (14, 'photo');
        INSERT INTO EventsMetaData VALUES (12, 1, 'x'), (14, 2, 'y');";

    #[test]
    fn schema_69_becomes_83() {
        let d = tempfile::tempdir().unwrap();
        let db = d.path().join("h.db");
        let con = Connection::open(&db).unwrap();
        con.execute_batch(SCHEMA_69).unwrap();
        to_83(&con).unwrap();
        let one = |sql: &str| -> i64 { con.query_row(sql, [], |r| r.get(0)).unwrap() };
        let texts = |sql: &str| -> Vec<String> {
            let mut st = con.prepare(sql).unwrap();
            st.query_map([], |r| r.get_ref(0).map(crate::base::sqlite::text)).unwrap().map(|x| x.unwrap()).collect()
        };
        let gone = texts(
            "select name from sqlite_master where name in ('Messages', 'Calls', 'LikeRelation', 'MessageInfo') \
             or type = 'trigger'",
        );
        assert!(gone.is_empty(), "{gone:?}");
        assert_eq!(crate::viber::schema::version(&con, "main"), Some(83));
        assert_eq!(
            texts("select EventID || ':' || MessageType from Events order by EventID"),
            ["1:1", "2:4", "3:6", "4:1", "5:8", "6:80", "7:80", "14:2"]
        );
        assert_eq!(
            texts("select Body from Events where EventID in (2, 3, 4) order by EventID"),
            ["321", "ptt-id", "the subject"]
        );
        assert_eq!(texts("select Info from Events where EventID = 5"), ["{\"fmtMsgContent\":[{\"type\":\"b\"}]}"]);
        let call: Value = serde_json::from_str(&texts("select Info from Events where EventID = 6")[0]).unwrap();
        assert_eq!(call["desktop_info"], serde_json::json!({"call_type": 0, "call_status": 6}));
        assert_eq!(one("select Duration from Events where EventID = 6"), 15);
        // Alice's two likes: the newer by server token wins; the owner's emoji is being sent; no chat - gone
        assert_eq!(
            texts(
                "select ContactID || ':' || ReactionType || ':' || Status || ':' || Token from Reactions order by ContactID"
            ),
            ["1:e:132:0", "2:2:2:5000000002"]
        );
        // Viber's tables declare foreign keys; the transfer and metadata of the photo stay
        assert_eq!(one("select count(*) from DownloadFile"), 1);
        assert_eq!(one("select count(*) from EventsMetaData"), 1);
        assert!(one("select seq from sqlite_sequence where name = 'Events'") >= 13);
        for column in ["ChatID", "Token"] {
            let plan: String = con
                .query_row(&format!("explain query plan select * from Events where {column} = 10"), [], |r| r.get(3))
                .unwrap();
            assert!(plan.starts_with("SEARCH"), "{column} is found by an index: {plan}");
        }
        drop(con);
        let data = Data::open(&db, Some("375000000001")).unwrap();
        let mut got = Vec::new();
        data.messages(&Query { reactions: true, ..Default::default() }, |m| {
            got.push(m.kind.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!(
            got,
            ["text", "sticker", "voice", "text", "formatted", "call", "call", "reaction", "reaction", "photo"]
        );
    }

    /// SCHEMA_69 as Viber 13.9 keeps it (spec 016): Versions in five columns with the string schema, Messages
    /// without the columns of step 51, Contact with the columns steps 24 and 63 drop.
    fn schema_13_9() -> String {
        SCHEMA_69
            .replace(
                "CREATE TABLE Versions(VersionNumber TEXT, TimeStamp INTEGER);",
                "CREATE TABLE Versions(VersionID INTEGER PRIMARY KEY AUTOINCREMENT, VersionNumber VARCHAR(20),
                     TimeStamp LONGINT NOT NULL, Status SMALLINT NOT NULL, Title VARCHAR(200));",
            )
            .replace(
                "INSERT INTO Versions VALUES ('69.0.0.0', 1);",
                "INSERT INTO Versions VALUES (1, '13.9.0.2', 1, 3, 'v');",
            )
            .replace(", SelfReaction TEXT, PrevSelfReaction TEXT)", ")")
            .replace(", SelfReaction)", ", PrevReaction)")
            .replace("MID TEXT);", "MID TEXT, ViberContact SMALLINT, EncryptedNumber TEXT, VID TEXT);")
            .replace("'+375000000001', 'mid-me')", "'+375000000001', 'mid-me', 1, null, null)")
            .replace("'+375000000002', 'mid-a')", "'+375000000002', 'mid-a', 1, 'enc', 'vid')")
    }

    #[test]
    fn an_older_schema_becomes_83_like_69() {
        let d = tempfile::tempdir().unwrap();
        let messages = |sql: &str| -> (Vec<String>, Vec<String>) {
            let db = d.path().join(format!("{}.db", sql.len()));
            let con = Connection::open(&db).unwrap();
            con.execute_batch(sql).unwrap();
            to_83(&con).unwrap();
            let versions: Vec<String> = {
                let mut st = con.prepare("select VersionNumber from Versions order by rowid").unwrap();
                st.query_map([], |r| r.get(0)).unwrap().map(|x| x.unwrap()).collect()
            };
            drop(con);
            let mut got = Vec::new();
            Data::open(&db, Some("375000000001"))
                .unwrap()
                .messages(&Query { reactions: true, ..Default::default() }, |m| {
                    got.push(format!("{}:{}:{}", m.kind, m.text, m.time));
                    Ok(())
                })
                .unwrap();
            (got, versions)
        };
        let (of_69, v69) = messages(SCHEMA_69);
        let (of_13_9, v13) = messages(&schema_13_9());
        assert_eq!(of_13_9, of_69, "the same messages");
        assert_eq!((v69.first().map(String::as_str), v69.len()), (Some("69.0.0.0"), 1 + 14));
        let steps: Vec<String> = (18..=83).map(|n| format!("{n}.0.0.0")).collect();
        assert_eq!(v13, [vec!["13.9.0.2".to_string()], steps].concat(), "the string schema, then every step");
    }

    #[test]
    fn a_trimmed_database_gets_what_is_missing() {
        let d = tempfile::tempdir().unwrap();
        let con = Connection::open(d.path().join("h.db")).unwrap();
        con.execute_batch(
            "create table Events(EventID INTEGER PRIMARY KEY, TimeStamp INT, Direction INT, Type INT, ChatID INT,
                                 ContactID INT, Token INT);
             create table Messages(EventID INT, Type INT, Body TEXT, Info TEXT);
             insert into Events values (1, 1765000000000, 0, 0, 10, 2, 101);
             insert into Messages values (1, 1, 'hi', null);",
        )
        .unwrap();
        to_83(&con).unwrap();
        let body: String = con.query_row("select Body from Events", [], |r| r.get(0)).unwrap();
        assert_eq!(body, "hi");
    }
}
