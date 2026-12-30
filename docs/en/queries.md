# Query samples

Typical queries to [the database](schema.md) for `viberdb sql`; rarer ones are written from the
tables and [the codes](codes.md). Each sample has a query for each supported schema: 69 (Viber 27.x)
and 83, 85, 86 (Viber 29.x); `viberdb info` tells the schema of an account. A backup copy is always in
the newest schema (83).

The values in the samples (chat 10, the token 1001, the owner's contact 1) are those of the synthetic
history the tests run them on; take your own from `viberdb chats`, `viberdb contacts` and the `token`
of `messages --format json`. The owner is the contact whose `Number` is the phone of the account,
usually 1.

* Run a sample as one argument: `viberdb sql "select ..."`; `--format tsv` or `json` for parsing.
* `Info` is JSON; `json_extract` fails on a text that is not JSON, so a condition on a key is
  written as `case when json_valid(Info) then json_extract(Info, '$.key') end`.
* Names may have the isolation marks U+2068 and U+2069 around them: `trim(name, char(8296, 8297))`
  removes them.
* `like` and `lower` fold only Latin letters; for words in other alphabets, forms and typos use
  `viberdb search`.

### 1. The messages of a chat for a period

The messages of chat 70 from 06:07 to 06:10 local time on 2025-12-06, in time order.

```sql
-- schema 69
select datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time, e.Direction direction,
       e.ContactID author, m.Type type, m.Body body
  from Events e join Messages m on m.EventID = e.EventID
 where e.ChatID = 70 and e.Type = 0
   and e.TimeStamp >= strftime('%s', '2025-12-06 06:07', 'utc') * 1000
   and e.TimeStamp < strftime('%s', '2025-12-06 06:10', 'utc') * 1000
 order by e.TimeStamp;
```

```sql
-- schemas 83, 85, 86
select datetime(TimeStamp / 1000, 'unixepoch', 'localtime') time, Direction direction,
       ContactID author, MessageType type, Body body
  from Events
 where ChatID = 70 and coalesce(MessageType, 0) <> 80
   and TimeStamp >= strftime('%s', '2025-12-06 06:07', 'utc') * 1000
   and TimeStamp < strftime('%s', '2025-12-06 06:10', 'utc') * 1000
 order by TimeStamp;
```

Columns: `time` (local), `direction` (1 own), `author` (`ContactID`), `type` (the code of the
message), `body`.

### 2. Who wrote how much

Messages per author in all chats, calls left out.

```sql
-- schema 69
select case when e.Direction = 1 then 'me'
            else trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297))
       end author,
       count(*) messages
  from Events e left join Contact c on c.ContactID = e.ContactID
 where e.Type = 0
 group by author order by messages desc, author;
```

```sql
-- schemas 83, 85, 86
select case when e.Direction = 1 then 'me'
            else trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297))
       end author,
       count(*) messages
  from Events e left join Contact c on c.ContactID = e.ContactID
 where coalesce(e.MessageType, 0) <> 80
 group by author order by messages desc, author;
```

Columns: `author` (`me`, the name in the address book, the Viber name or the phone), `messages`. Add
`and e.ChatID = ...` for one chat, `e.TimeStamp >= ...` for a period.

### 3. Replies to a message

The messages that quote the message with the token 1001.

```sql
-- schema 69
select e.Token token, datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time, e.ContactID author,
       m.Body body
  from Events e join Messages m on m.EventID = e.EventID
 where e.Type = 0
   and case when json_valid(m.Info) then json_extract(m.Info, '$.quote.token') end = 1001
 order by e.TimeStamp;
```

```sql
-- schemas 83, 85, 86
select Token token, datetime(TimeStamp / 1000, 'unixepoch', 'localtime') time, ContactID author,
       Body body
  from Events
 where case when json_valid(Info) then json_extract(Info, '$.quote.token') end = 1001
 order by TimeStamp;
```

Columns: `token` of the reply, `time`, `author`, `body`. The quoted text is in `Info.quote.text`.

### 4. Edits and deleted messages

The edits (with the token of the edited message and the new text) and the messages deleted for
everyone, in time order.

```sql
-- schema 69
select * from (
  select 'edited' what, case when json_valid(m.Info) then json_extract(m.Info, '$.edit.token') end message,
         datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time, m.Body body
    from Events e join Messages m on m.EventID = e.EventID
   where e.Type = 0 and message is not null
  union all
  select 'deleted', e.Token, datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime'), null
    from Events e join Messages m on m.EventID = e.EventID
   where e.Type = 0 and m.Type = 72
) order by time;
```

```sql
-- schemas 83, 85, 86
select * from (
  select 'edited' what, case when json_valid(Info) then json_extract(Info, '$.edit.token') end message,
         datetime(TimeStamp / 1000, 'unixepoch', 'localtime') time, Body body
    from Events
   where message is not null
  union all
  select 'deleted', Token, datetime(TimeStamp / 1000, 'unixepoch', 'localtime'), null
    from Events
   where MessageType = 72
) order by time;
```

Columns: `what` (`edited`, `deleted`), `message` (the token of the edited or deleted message),
`time` (of the edit; of a deleted message its own time), `body` (the new text). The edited message
already has the new text; the text of a deleted message is gone (a backup copy keeps it, see
[viberdb tables](schema.md#viberdb-tables-in-a-backup-copy)).

### 5. Reactions to a message

Who reacted to the message with the token 1002, and how.

```sql
-- schema 69
select e.ContactID who,
       trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297)) name,
       m.PGIsLiked kind, datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time
  from LikeRelation l join Events e on e.EventID = l.LikeEventID
  join Messages m on m.EventID = e.EventID
  left join Contact c on c.ContactID = e.ContactID
 where l.MessageToken = 1002 and e.Type = 3
 order by e.TimeStamp;
```

```sql
-- schemas 83, 85, 86
select r.ContactID who,
       trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297)) name,
       r.ReactionType kind, datetime(r.TimeStamp / 1000, 'unixepoch', 'localtime') time
  from Reactions r left join Contact c on c.ContactID = r.ContactID
 where r.MessageToken = 1002
 order by r.TimeStamp;
```

Columns: `who` (`ContactID`), `name`, `kind` ([the kind](codes.md#reaction-kinds): 1 heart, ...
6 thumbs up, an emoji; 0 or empty - taken back), `time`. Schema 69 keeps every like event (a changed
like is a new row), 83, 85 and 86 only the last reaction of each person.

### 6. The files of messages

The files of chat 10: name, size, MD5 and where they are on disk.

```sql
-- schema 69
select e.Token token, m.Type type, json_extract(m.Info, '$.fileInfo.FileName') file_name,
       json_extract(m.Info, '$.fileInfo.FileSize') size, json_extract(m.Info, '$.fileInfo.FileHash') md5,
       m.PayloadPath path, m.ThumbnailPath thumbnail
  from Events e join Messages m on m.EventID = e.EventID
 where e.ChatID = 10 and e.Type = 0 and m.Type in (2, 3, 11)
 order by e.TimeStamp;
```

```sql
-- schemas 83, 85, 86
select Token token, MessageType type, json_extract(Info, '$.fileInfo.FileName') file_name,
       json_extract(Info, '$.fileInfo.FileSize') size, json_extract(Info, '$.fileInfo.FileHash') md5,
       PayloadPath path, ThumbnailPath thumbnail
  from Events
 where ChatID = 10 and MessageType in (2, 3, 11)
 order by TimeStamp;
```

Columns: `token`, `type` (2 photo, 3 video, 11 file), `file_name`, `size` (bytes), `md5` (base64),
`path` (where Viber saved it, empty when not downloaded), `thumbnail`. `viberdb attachments` also
finds files that were moved.

### 7. Calls

All calls, newest first.

```sql
-- schema 69
select datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time, e.ChatID chat, e.Direction direction,
       c.Type call_type, c.Status call_status, c.Duration duration
  from Events e join Calls c on c.EventID = e.EventID
 where e.Type = 1
 order by e.TimeStamp desc;
```

```sql
-- schemas 83, 85, 86
select datetime(TimeStamp / 1000, 'unixepoch', 'localtime') time, ChatID chat, Direction direction,
       json_extract(Info, '$.desktop_info.call_type') call_type,
       json_extract(Info, '$.desktop_info.call_status') call_status, Duration duration
  from Events
 where MessageType = 80
 order by TimeStamp desc;
```

Columns: `time`, `chat`, `direction` (1 own call), `call_type`, `call_status` ([codes](codes.md#calls)),
`duration` (seconds; 0 - did not take place on this device).

### 8. The members of a group

The members of chat 20 with their roles.

```sql
-- schemas 69, 83, 85, 86
select r.ContactID contact,
       trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297)) name,
       r.PGRole role
  from ChatRelation r join Contact c on c.ContactID = r.ContactID
 where r.ChatID = 20
 order by r.PGRole desc, r.ContactID;
```

Columns: `contact` (`ContactID`), `name`, `role` ([codes](codes.md#member-roles): 2 administrator,
1 member). Viber keeps the members of now; who joined or left when is in the service messages 66,
67, 69, 77.

### 9. Text search

Messages with "line" in the text in all chats, newest first.

```sql
-- schema 69
select e.ChatID chat, datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time, m.Body body
  from Events e join Messages m on m.EventID = e.EventID
 where e.Type = 0 and m.Body like '%line%'
 order by e.TimeStamp desc;
```

```sql
-- schemas 83, 85, 86
select ChatID chat, datetime(TimeStamp / 1000, 'unixepoch', 'localtime') time, Body body
  from Events
 where Body like '%line%' and coalesce(MessageType, 0) <> 80
 order by TimeStamp desc;
```

Columns: `chat`, `time`, `body`. `like` ignores the case of Latin letters only.

### 10. A message with its chat, author and local time

The last three messages of all chats: the name of the chat (for a direct chat the other person), the
author and the local time.

```sql
-- schema 69
select datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time,
       trim(coalesce(nullif(ch.Name, ''),
                     (select coalesce(nullif(o.Name, ''), nullif(o.ClientName, ''), o.Number)
                        from ChatRelation r join Contact o on o.ContactID = r.ContactID
                       where r.ChatID = ch.ChatID and r.ContactID <> 1 order by r.ContactID limit 1)),
            char(8296, 8297)) chat,
       case when e.Direction = 1 then 'me'
            else trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297))
       end author,
       m.Type type, m.Body body
  from Events e join Messages m on m.EventID = e.EventID
  join ChatInfo ch on ch.ChatID = e.ChatID
  left join Contact c on c.ContactID = e.ContactID
 where e.Type = 0
 order by e.TimeStamp desc limit 3;
```

```sql
-- schemas 83, 85, 86
select datetime(e.TimeStamp / 1000, 'unixepoch', 'localtime') time,
       trim(coalesce(nullif(ch.Name, ''),
                     (select coalesce(nullif(o.Name, ''), nullif(o.ClientName, ''), o.Number)
                        from ChatRelation r join Contact o on o.ContactID = r.ContactID
                       where r.ChatID = ch.ChatID and r.ContactID <> 1 order by r.ContactID limit 1)),
            char(8296, 8297)) chat,
       case when e.Direction = 1 then 'me'
            else trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297))
       end author,
       e.MessageType type, e.Body body
  from Events e
  join ChatInfo ch on ch.ChatID = e.ChatID
  left join Contact c on c.ContactID = e.ContactID
 where coalesce(e.MessageType, 0) <> 80
 order by e.TimeStamp desc limit 3;
```

Columns: `time` (local), `chat`, `author`, `type`, `body`. `1` is the owner's `ContactID`.
