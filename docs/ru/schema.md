# База Viber Desktop

На этой странице - таблицы базы аккаунта Viber Desktop для команды `sql` и любой программы для
SQLite: [коды](codes.md) их столбцов, [примеры запросов](queries.md), [версии Viber и
схемы](versions.md) с переходами между ними.
Сведения взяты из Viber Desktop для Linux 27.3.0.2 и 29.7.0.15, macOS и Windows 29.9.2, а также из
Windows 13.9.1.10-27.3.0, поставленных одна поверх другой на один профиль; что прочитано только из
программы Viber и не видено в данных, отмечено на [странице кодов](codes.md).

## Что читает `sql`

* `viberdb sql ЗАПРОС` выполняет один читающий запрос на расшифрованной копии аккаунта в кэше
  (`~/.cache/viberdb/<телефон>.db`), сверенной с профилем перед запросом: таблицы схемы живого
  профиля.
* `viberdb --backup DIR sql ЗАПРОС` читает историю резервной копии (`DIR/<телефон>/history-<N>.db`):
  таблицы самой новой схемы, которую знает viberdb (83), и [таблицы viberdb](#таблицы-viberdb-в-резервной-копии).
* `viberdb --plain FILE sql ЗАПРОС` читает расшифрованную копию, записанную `decrypt -o`, или историю
  резервной копии.
* `sql` только читает: SELECT и читающие pragma (`table_info`, `index_list`, ...); запись, `ATTACH`,
  `VACUUM INTO`, установка pragma и расширения отклоняются с кодом выхода 1.
* История резервной копии и файл `decrypt -o` - обычные файлы SQLite: их открывает любая программа
  для SQLite, например `sqlite3 -readonly DIR/<телефон>/history-1.db`. `viber.db` в профиле
  зашифрован и для других программ не годится.

## Файлы

Профиль - `~/.ViberPC` в Linux, `~/Library/Application Support/ViberPC` в macOS и
`%APPDATA%\ViberPC` в Windows; внутри всё устроено одинаково.

* `config.db` - аккаунты и их настройки; обычный SQLite во всех версиях.
* `<телефон>/viber.db` - история аккаунта: SQLite SEE (зашифрован) или обычный SQLite (старые
  профили, см. [версии Viber](versions.md)), в режиме WAL (`viber.db-wal` хранит последние изменения).
* `<телефон>/data.db` - `DataTable(Key, Category, Value)`, настройки клиента, не история.
* `<телефон>/Thumbnails/` - превью фото и видео; `<телефон>/Avatars/<Contact.DownloadID>` - аватары
  контактов (JPEG без расширения); `<телефон>/Icons/<ChatInfo.IconID>.jpg` - картинки групп.
* `~/Documents/ViberDownloads/` - полученные и скачанные файлы. Голосовые сообщения не сохраняются.

### config.db

* `Accounts` - строка на аккаунт: `ID` (телефон без `+`, имя каталога аккаунта), `NickName`,
  `DownloadID` (свой аватар), `PhotoPath`, `IsDefault` (1 - аккаунт, который открывает Viber),
  `IsAutoSignIn`, `IsValid`, `TimeStamp` (часть ключа, см. [Ключи](keys.md)), `ActivationVersion`;
  `DeviceKey`, `Token` и `Email` - секреты аккаунта, viberdb их не печатает.
* `CommonSettings(Title, Value)` - настройки клиента.
* `UserSettings(ID, Title, Value)` - настройки аккаунта (`ID` = `Accounts.ID`), например
  `UILanguage`, `ViberThemeId`; `SecuredData` включает шифрование открытой базы (см.
  [версии Viber](versions.md)).

## Схема базы

* `Versions(VersionNumber, TimeStamp)` - строка на каждый выполненный Viber шаг схемы: `69.0.0.0`,
  `83.0.0.0`, ...; последняя строка - схема базы, `TimeStamp` в секундах (время Unix).
  В Viber 13.9 таблица другая, `Versions(VersionID, VersionNumber, TimeStamp, Status, Title)`, со
  строковой схемой `13.9.0.2`.
* Строка `ViberVersion` в `Settings` - Viber, который писал в базу последним.
* `viberdb info` показывает оба значения для каждого аккаунта: `schema_version`, `viber_version`, и
  `schema_described` (false - эта документация схему не описывает, примеры могут не подойти).
* Два поколения различаются по таблицам: `Events.MessageType` есть только в таблицах 29.x (83, 85, 86);
  без него в базе таблицы 27.x и старше (69 и старые схемы).

```sql
select VersionNumber, datetime(TimeStamp, 'unixepoch') from Versions order by rowid;
select Value from Settings where Title = 'ViberVersion';
```

## Время и номера

* `TimeStamp` событий, реакций и чатов - миллисекунды с 1970-01-01 UTC; местное время:
  `datetime(TimeStamp / 1000, 'unixepoch', 'localtime')`.
* `EventID`, `ChatID`, `ContactID`, `ReactionID` - номера этой базы (`AUTOINCREMENT`); другая
  установка нумерует ту же историю заново.
* `Events.Token` - глобальный номер сообщения: один и тот же на всех устройствах аккаунта и у всех
  участников чата. Ответы, правки и реакции называют сообщения по нему.
* `ChatInfo.Token` - глобальный номер группы или сообщества; у личных чатов пуст (личный чат узнают по
  собеседнику).
* `Contact.MID` - номер участника в Viber; служебные сообщения называют участников по нему.

## Таблицы схемы 69 (Viber 27.x)

В схеме 69 история лежит в `Events` (строка на событие), содержимое - в `Messages`, звонки - в
`Calls`, лайки - событиями, связанными через `LikeRelation`.
У старых схем (`13.9.0.2`-67) те же таблицы, с несколькими столбцами больше или меньше, см.
[версии Viber](versions.md).

### Events

Строка на событие: сообщение, звонок, лайк.

| Столбец | Смысл |
| --- | --- |
| `EventID` | номер события; по нему присоединяются `Messages`, `Calls`, `LikeRelation`, `DownloadFile`, `UploadFile`, `EventsMetaData`, `Reminders` |
| `TimeStamp` | время, мс UTC |
| `Direction` | 0 входящее, 1 исходящее (своё) |
| `Type` | 0 сообщение, 1 звонок, 3 лайк ([коды](codes.md#eventstype-схема-69)) |
| `ChatID` | чат (`ChatInfo`) |
| `ContactID` | автор (`Contact`); у своих лайков его может не быть - смотрите `Direction` |
| `Token` | глобальный номер сообщения |
| `Flags` | флаги события (смысл неизвестен) |
| `IsRead` | 1 - прочитано |
| `IsSessionLifeTime`, `ContactLongitude`, `ContactLatitude`, `SortOrder`, `Seq` | служебные: порядок и прочее |

### Messages

Содержимое сообщения или лайка, строка на `EventID`.

| Столбец | Смысл |
| --- | --- |
| `EventID` | событие |
| `Type` | тип сообщения ([коды](codes.md#типы-сообщений)) |
| `Status` | состояние ([коды](codes.md#состояние-сообщения)) |
| `Body` | текст; у лайка - `Token` сообщения, которое лайкнули; у служебного сообщения - номера участников |
| `Subject` | тема (редко; 29.x переносит её в `Body`, когда `Body` пуст) |
| `Info` | JSON: файлы, ответы, правки, пересылки, превью ([ключи](codes.md#json-в-info)) |
| `Flag` | флаг сообщения, биты ([коды](codes.md#флаг-сообщения)) |
| `ClientFlag` | флаг клиента, биты ([коды](codes.md#флаг-клиента)) |
| `PayloadPath` | путь к файлу сообщения на диске, если он скачан |
| `ThumbnailPath` | путь к превью |
| `StickerID` | номер стикера (тип 4) |
| `PttID` | номер загрузки голосового сообщения (тип 6), не файл |
| `PttStatus` | состояние голосового сообщения |
| `Duration` | длительность голосового сообщения, мс |
| `PGMessageId` | номер сообщения в сообществе |
| `PGIsLiked` | у лайка - вид лайка ([коды](codes.md#виды-реакций)) |
| `PGLikeCount`, `FollowersLikeCount` | счётчики лайков |
| `MembersReactions`, `AdminsReactions` | счётчики реакций по видам, JSON `{"<вид>": <число>}` (с Viber 21.6) |
| `PrevReaction` | прежний вид изменённого лайка |
| `SelfReaction`, `PrevSelfReaction` | эмодзи реакции вида 7 (со схемы 51) |
| `AppId` | номер бота или приложения |

### Calls

Строка на звонок: `EventID`, `Type` (вид звонка), `Status` (исход), `Duration` (секунды), см.
[коды](codes.md#звонки).

### LikeRelation

`LikeEventID` (`EventID` события-лайка) и `MessageToken` (`Token` сообщения, которое лайкнули).

### ChatInfo

Строка на чат.

| Столбец | Смысл |
| --- | --- |
| `ChatID` | номер чата |
| `Name` | имя группы или сообщества; у личного чата пусто |
| `Token` | глобальный номер группы или сообщества; у личных чатов пуст |
| `Flags` | биты; 4 - группа или сообщество ([коды](codes.md#флаги-чата)) |
| `PGType` | 255 группа или личный чат, 3 сообщество или канал ([коды](codes.md#вид-чата)) |
| `TimeStamp` | мс UTC |
| `IconID` | картинка группы: `<телефон>/Icons/<IconID>.jpg` |
| `BackgroundID` | фон |
| `LastReadMessageToken`, `LastSeenMessageToken` | `Token` последнего прочитанного и просмотренного сообщения |
| `LastReadMessageId`, `PGLastMessageID` | в сообществе: `PGMessageId` последнего прочитанного и последнего сообщения |
| `MetaData` | JSON: закреплённое сообщение (`PinInfo`), папки, данные бизнес-чатов |
| `PGUri`, `PGRevision`, `PGCountry`, `PGTags`, `PGTabLine`, `PGWatchersCount`, `PGSearchFlags`, `PGSearchExFlags`, `PGLongtitude`, `PGLatitude` | поля сообществ |

### ChatRelation

Участники чатов: `ChatID`, `ContactID`, `PGRole` (роль, [коды](codes.md#роли-участников)).
У личного чата две строки: владелец и собеседник.
У сообществ строки владельца часто нет; время вступления участника Viber не хранит.

### Contact

Строка на каждого человека, которого знает Viber: адресная книга, участники групп, авторы сообщений.

| Столбец | Смысл |
| --- | --- |
| `ContactID` | номер контакта |
| `Name` | имя в адресной книге владельца (может содержать знаки изоляции U+2068 и U+2069) |
| `ClientName` | имя, которое человек задал в Viber |
| `Number` | телефон |
| `MID`, `EncryptedMID` | номера участника в Viber |
| `ABContact` | 1 - есть в адресной книге |
| `DownloadID` | аватар: `<телефон>/Avatars/<DownloadID>` |
| `DateOfBirth` | `ГГГГ-ММ-ДД` |
| `ContactFlags`, `SortName`, `Timestamp` | флаги, ключ сортировки, время изменения |

Владелец аккаунта - контакт, у которого `Number` совпадает с телефоном аккаунта (обычно `ContactID` 1).

### Другие таблицы

* `ChatsMetaData(ChatToken, Type, Value)` - метаданные чатов по `ChatInfo.Token` (у личного чата -
  `MID` собеседника).
* `ContactMetaData(ContactToken, Type, Value)` - метаданные контактов по `Number`, `MID` или
  `EncryptedMID` (со схемы 49).
* `EventsMetaData(EventID, Type, Value)` - метаданные событий.
* `DownloadFile(DownloadID, EventID, Type, DownloadStatus, TempFileName, Checksum)` - скачивание файлов
  сообщений; `UploadFile(EventID, ObjectID, EncryptionParams, Checksum)` - отправка.
* `Reminders(ChatID, EventID, RepeatMode, TimeStamp, OriginalTimeStamp, DismissTimeStamp, Title,
  AdvanceToEvent, Flags)` - напоминания о сообщениях.
* `RecycleBin(DownloadID, Type)` - файлы, которые Viber должен удалить (аватары, превью, картинки).
* `Settings(Title, Value)` - настройки аккаунта, среди них `ViberVersion`.
* `Versions` - схема (выше).
* Представления `EventInfo`, `MessageInfo` - `Events` вместе с `Messages`, `Calls` и `ChatInfo`, как
  их читает Viber; только в схеме 69 и старше.

Связи: `Events.ChatID` -> `ChatInfo.ChatID`, `Events.ContactID` -> `Contact.ContactID`,
`Messages.EventID` и `Calls.EventID` -> `Events.EventID`, `LikeRelation.LikeEventID` ->
`Events.EventID`, `LikeRelation.MessageToken` -> `Events.Token`, `ChatRelation` -> `ChatInfo`
и `Contact`, `Info.quote.token` и `Info.edit.token` -> `Events.Token`.

## Таблицы схем 83 и 85 (Viber 29.x)

В схеме 83 (Viber 29.7) сообщение или звонок - одна строка `Events`, реакции - в `Reactions`; нет
`Messages`, `Calls`, `LikeRelation` и представлений. В схемах 85 (Viber 29.9.2) и 86 (Viber 29.11) те же таблицы.
Остальные таблицы - как в 69. Как история 69 становится 83 - в [версиях Viber](versions.md#от-69-к-83).

### Events

| Столбец | Смысл |
| --- | --- |
| `EventID`, `TimeStamp`, `Direction`, `ChatID`, `ContactID`, `Token`, `Flags`, `SortOrder`, `Seq`, `ContactLongitude`, `ContactLatitude` | как в 69 |
| `MessageType` | тип сообщения ([коды](codes.md#типы-сообщений)); 80 - звонок |
| `MessageStatus` | состояние ([коды](codes.md#состояние-сообщения)) |
| `Body` | текст; у стикера его номер; у голосового номер загрузки; у служебного сообщения номера участников |
| `Info` | JSON; у звонка `desktop_info.call_type` и `call_status` |
| `MessageFlag`, `ClientFlag` | флаги 69 `Messages.Flag` и `ClientFlag` |
| `Duration` | звонок: секунды; голосовое сообщение: мс |
| `PayloadPath`, `ThumbnailPath`, `PGMessageId`, `PGIsLiked`, `PGLikeCount`, `AppId`, `FollowersLikeCount`, `AdminsReactions`, `MembersReactions`, `PrevReaction`, `SelfReaction`, `PrevSelfReaction` | как в `Messages` 69 |

Нет `Events.Type`, `IsRead`, `IsSessionLifeTime`, `Subject`, `StickerID`, `PttID`, `PttStatus`.

### Reactions

Строка на чат, сообщение и человека: последняя реакция.

| Столбец | Смысл |
| --- | --- |
| `ReactionID` | номер реакции |
| `ChatID` | чат |
| `MessageToken` | `Token` сообщения, на которое реакция |
| `ContactID` | кто отреагировал: у своих реакций контакт владельца (0, если они пришли из 69) |
| `ReactionType` | вид текстом: `1`-`6`, эмодзи вида 7, пусто - реакция снята ([коды](codes.md#виды-реакций)) |
| `PrevReactionType` | прежний вид |
| `TimeStamp` | мс UTC |
| `Token` | номер реакции на сервере, 0 - неизвестен |
| `Status` | состояние, как у сообщения |
| `Seq`, `SentReactionType`, `SentToken` | состояние отправки |

Связи: `Reactions.ChatID` -> `ChatInfo.ChatID`, `Reactions.MessageToken` -> `Events.Token`,
`Reactions.ContactID` -> `Contact.ContactID`; остальное как в 69.

## Таблицы viberdb в резервной копии

В истории резервной копии (`КАТАЛОГ/<телефон>/history-<N>.db`) таблицы Viber - как в профиле при
последнем обновлении копии, со строками, которых в профиле уже нет, и три таблицы viberdb. Время - мс
от эпохи (UTC), как `TimeStamp`. Триггеров Viber в копии нет.

* `ViberdbDeleted(EventID, Token, Noticed, DeletedFor)` - сообщения, удалённые в Viber после того, как
  они попали в копию: строка в `Events` (и `Messages` в 27.x) хранит прежнее содержимое; `Noticed` -
  когда удаление замечено; `DeletedFor` - `everyone` (в профиле оно стало кодом 72) или `me` (пропало
  из профиля: удалено у себя, чат очищен, история не восстановилась). Сообщение старше самого старого
  сообщения профиля и запись сообщества старше самой старой оставшейся там (кроме закреплённых)
  остаются без пометки.
* `ViberdbOrigin(EventID, Token, Schema, Profile, Source)` - только сообщения не в том виде, как их
  хранит Viber: `Schema` - схема, из которой viberdb перевёл строку (69); `Profile` = 0 у сообщения,
  которого копия не видела в профиле; `Source` - источник `backup --add`, который его принёс, как его
  указали (с viberdb 0.11.0; раньше null). Нет строки - сообщение в том виде, как его хранит Viber.
* `ViberdbMembers(ChatID, ContactID, Change, Noticed)` - изменения состава чатов, замеченные копией:
  `Change` - `joined` или `left`. В `ChatRelation` - участники по профилю; вышедшие остаются в
  `Contact`.

Строки, которых в профиле уже нет, сохраняют `EventID`, `ContactID`, `ChatID` и `ReactionID`, если
профиль их не занял; иначе получают отрицательные номера (у Viber положительные). Контакты и чаты копии
сопоставляются с профилем по `MID` или телефону и по `ChatInfo.Token` или собеседнику, поэтому профиль,
пронумерованный заново (новая установка), соединяется правильно.

```sql
-- сообщения, удалённые в Viber, сначала новые
select datetime(d.Noticed / 1000, 'unixepoch', 'localtime') noticed, d.DeletedFor, e.ChatID, e.Body
  from ViberdbDeleted d join Events e on e.EventID = d.EventID order by d.Noticed desc;
```
