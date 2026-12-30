# Примеры запросов

Типичные запросы к [базе](schema.md) для `viberdb sql`; более редкие пишутся по таблицам и
[кодам](codes.md). В каждом примере есть запрос для каждой поддерживаемой схемы: 69 (Viber 27.x) и
83, 85, 86 (Viber 29.x); схему аккаунта показывает `viberdb info`. Резервная копия всегда в самой новой
схеме (83).

Значения в примерах (чат 10, номер сообщения 1001, контакт владельца 1) взяты из синтетической
истории, на которой их проверяют тесты; свои берите из `viberdb chats`, `viberdb contacts` и `token`
в `messages --format json`. Владелец - контакт, у которого `Number` совпадает с телефоном аккаунта,
обычно 1.

* Запрос передаётся одним аргументом: `viberdb sql "select ..."`; для разбора - `--format tsv` или
  `json`.
* `Info` - JSON; `json_extract` падает на тексте, который не JSON, поэтому условие на ключ записано
  как `case when json_valid(Info) then json_extract(Info, '$.key') end`.
* Вокруг имён могут быть знаки изоляции U+2068 и U+2069: `trim(name, char(8296, 8297))` их убирает.
* `like` и `lower` не различают регистр только латинских букв; для слов на других алфавитах, форм
  слов и опечаток есть `viberdb search`.

### 1. Сообщения чата за период

Сообщения чата 70 с 06:07 до 06:10 по местному времени 2025-12-06, по порядку времени.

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

Столбцы: `time` (местное), `direction` (1 - своё), `author` (`ContactID`), `type` (код сообщения),
`body`.

### 2. Кто сколько написал

Сообщения по авторам во всех чатах, без звонков.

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

Столбцы: `author` (`me`, имя в адресной книге, имя в Viber или телефон), `messages`. Для одного чата
добавьте `and e.ChatID = ...`, для периода - `e.TimeStamp >= ...`.

### 3. Ответы на сообщение

Сообщения, которые цитируют сообщение с номером 1001.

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

Столбцы: `token` ответа, `time`, `author`, `body`. Цитируемый текст - в `Info.quote.text`.

### 4. Правки и удалённые сообщения

Правки (с номером исправленного сообщения и новым текстом) и сообщения, удалённые у всех, по порядку
времени.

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

Столбцы: `what` (`edited`, `deleted`), `message` (номер исправленного или удалённого сообщения),
`time` (правки; у удалённого - его собственное время), `body` (новый текст). В исправленном сообщении
уже новый текст; текста удалённого больше нет (резервная копия его хранит, см.
[таблицы viberdb](schema.md#таблицы-viberdb-в-резервной-копии)).

### 5. Реакции на сообщение

Кто и как отреагировал на сообщение с номером 1002.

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

Столбцы: `who` (`ContactID`), `name`, `kind` ([вид](codes.md#виды-реакций): 1 сердце, ... 6 палец
вверх, эмодзи; 0 или пусто - снята), `time`. В схеме 69 хранится каждое событие-лайк (изменённый
лайк - новая строка), в 83, 85 и 86 - только последняя реакция каждого человека.

### 6. Файлы сообщений

Файлы чата 10: имя, размер, MD5 и где они на диске.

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

Столбцы: `token`, `type` (2 фото, 3 видео, 11 файл), `file_name`, `size` (байты), `md5` (base64),
`path` (куда Viber его сохранил, пусто, если не скачан), `thumbnail`. `viberdb attachments` находит и
перемещённые файлы.

### 7. Звонки

Все звонки, сначала новые.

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

Столбцы: `time`, `chat`, `direction` (1 - свой звонок), `call_type`, `call_status`
([коды](codes.md#звонки)), `duration` (секунды; 0 - на этом устройстве не состоялся).

### 8. Участники группы

Участники чата 20 с их ролями.

```sql
-- schemas 69, 83, 85, 86
select r.ContactID contact,
       trim(coalesce(nullif(c.Name, ''), nullif(c.ClientName, ''), c.Number), char(8296, 8297)) name,
       r.PGRole role
  from ChatRelation r join Contact c on c.ContactID = r.ContactID
 where r.ChatID = 20
 order by r.PGRole desc, r.ContactID;
```

Столбцы: `contact` (`ContactID`), `name`, `role` ([коды](codes.md#роли-участников): 2 администратор,
1 участник). Viber хранит нынешних участников; кто когда вошёл или вышел - в служебных сообщениях 66,
67, 69, 77.

### 9. Поиск по тексту

Сообщения со словом "line" в тексте во всех чатах, сначала новые.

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

Столбцы: `chat`, `time`, `body`. `like` не различает регистр только латинских букв.

### 10. Сообщение с чатом, автором и местным временем

Три последних сообщения всех чатов: имя чата (у личного - собеседник), автор и местное время.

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

Столбцы: `time` (местное), `chat`, `author`, `type`, `body`. `1` - `ContactID` владельца.
