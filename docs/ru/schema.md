# База Viber Desktop

Наблюдалось в Viber Desktop для Linux 27.3.0.2 и 29.7.0.15, macOS и Windows 29.9.2; коды могут меняться
от версии к версии.
`viberdb` различает две схемы по колонке `Events.MessageType`.

## Файлы

Профиль - `~/.ViberPC` на Linux, `~/Library/Application Support/ViberPC` на macOS и `%APPDATA%\ViberPC`
на Windows; устройство внутри одинаковое.

* `~/.ViberPC/config.db` - аккаунты (`Accounts`: `ID` = номер телефона, `NickName`, `TimeStamp`,
  `IsDefault`), настройки; не зашифрован.
* `~/.ViberPC/<телефон>/viber.db` - история, зашифрована, в режиме WAL (`viber.db-wal` хранит недавние
  изменения).
* `~/.ViberPC/<телефон>/Thumbnails/` - миниатюры фото и видео.
* `~/Documents/ViberDownloads/` - полученные файлы, которые были скачаны.

## Основные таблицы viber.db (27.x)

* `Events` - строка на событие: `EventID`, `TimeStamp` (мс от эпохи, UTC), `Direction` (0 входящее,
  1 исходящее), `Type`, `ChatID`, `ContactID` (автор), `Token` (глобальный номер сообщения), `Seq`.
* `Messages` - содержимое событий, связано по `EventID`: `Type`, `Body`, `Info` (JSON), `PayloadPath`,
  `ThumbnailPath`.
* `ChatInfo` - чаты: `ChatID`, `Name` (у групп; у личных чатов пусто), `Token`, `Flags`.
* `ChatRelation` - участники: `ChatID`, `ContactID`, `PGRole`.
* `Contact` - `ContactID`, `Name`, `ClientName`, `Number`, `MID`.
  Имена могут содержать знаки изоляции Unicode U+2068/U+2069.
  Владелец аккаунта - контакт, у которого `Number` совпадает с телефоном аккаунта (обычно `ContactID` 1).
* `Calls` - звонки, связаны с `Events` по `EventID`.
* `Settings` - `Title`, `Value`, например `ViberVersion`.

## Изменения в 29.x

* `Messages` и `Calls` исчезли: в самой `Events` есть `MessageType` (коды `Messages.Type` ниже),
  `Body`, `Info`, `PayloadPath`, `ThumbnailPath`, `Duration`; `Events.Type` нет.
* Каждая строка `Events` - сообщение или звонок; реакции переехали в `Reactions`: `ChatID`,
  `MessageToken` (`Token` отмеченного сообщения), `ContactID` (у своих реакций - контакт владельца),
  `ReactionType`, `TimeStamp`, `Token`.

## Events.Type (27.x)

* 0 - сообщение, см. `Messages.Type`.
* 3 - реакция (лайк); `Messages.Body` - `Token` отмеченного сообщения.

## Messages.Type (27.x), Events.MessageType (29.x)

| Код | Значение | Примечания |
|---|---|---|
| 1 | текст | `Body` |
| 2 | фото | `Info.fileInfo`, файл в `PayloadPath`, если скачан |
| 3 | видео | как фото |
| 4 | стикер | |
| 5 | место | |
| 6 | голосовое | видели в 29.x: `Info.audio_ptt`, `Body` - номер загрузки голосового сообщения (не файл) |
| 7 | голосовое | |
| 8 | форматированное | видели в 29.x: `Info.fmtMsgContent`, текст в `Body` |
| 9 | ссылка | `Body` или `Info.URL`, превью в `Info` |
| 10 | контакт | `Info.Name`, `Info.PhoneNumber` |
| 11 | файл | `Info.fileInfo.FileName` |
| 15 | закреп | `Info.pin` с закреплённым текстом |
| 66 | служебное | в группу добавлен участник: `Body` - номер участника (MID) |
| 72 | удалённое у всех | в него превращается сама строка сообщения: `Body` и `Info` очищены |
| 67, 69 | служебное | добавлено несколько участников, администратор удалил участника |
| 77 | служебное | участник вышел из группы |
| 80 | звонок | видели в 29.x: `Info.desktop_info.call_type`, `call_status` |

Код 7 взят из протокола Viber и в тестовых данных не встречался.
Неизвестные коды выводятся как `typeN`: в 29.x встречаются ещё 0 (без текста) и 65 (похожий на
служебные, с `Body`).

## JSON в Info

* `fileInfo`: `FileName`, `FileSize`, `FileExt`, `FileHash` (MD5 файла в base64, помогает найти
  скачанную копию), `mediaInfo`.
* `quote`: ответ - `token` и `text` цитируемого сообщения.
* `edit`: событие - правка, `token` изменённого сообщения (или предыдущей правки). Само сообщение
  меняется на месте (новый `Body`, `Info.desktop_info.edit_token`); видели в 27.x и 29.x.
* `messageReactions`: счётчики реакций.
* `pin`: закреплённое сообщение.
* `generalFwdInfo`: сообщение переслано (число пересылок, вид и номер исходного чата). У входящих
  пересланных также установлен бит 23 (0x800000) `Messages.Flag` (27.x) или `Events.MessageFlag`
  (29.x) - единственная отметка пересылок старше ключа (примерно до 2021 года); у своей пересылки в
  29.9.2 был флаг клиента 4 (`ClientFlag`). `Info.desktop_info.hasForwardIndication` есть лишь у части
  из них. viberdb показывает любую из этих отметок как `forwarded`.

## Со схемы 69 на 83

Viber 29.x при первом запуске переделывает базу 27.x; `viberdb backup` делает то же с историей копии
(переход восстановлен по Viber 29.7, у viberdb свои запросы):

* `Messages` и `Calls` переходят в `Events`: одна строка на сообщение или звонок, `Messages.Type`
  становится `MessageType`, `Status` - `MessageStatus`, `Flag` - `MessageFlag`; `EventID` сохраняется.
* В `Body` попадает номер стикера (`StickerID`), идентификатор голосового (`PttID`, если `Body` пуст)
  или тема (`Subject`, если `Body` пуст).
* Звонок - сообщение с кодом 80: `Info.desktop_info.call_type` и `call_status` (коды `Calls.Type` и
  `Calls.Status`), длительность - в `Duration`.
* Лайки (`Events.Type` 3 с `LikeRelation`) становятся `Reactions`: одна строка на чат, сообщение и
  человека, самый новый лайк (сначала ещё отправляемый); `ReactionType` - вид текстом, эмодзи для вида
  7, пусто для снятого.
* Теряются: `Events.IsRead`, `IsSessionLifeTime` и `Type`, `Messages.PttStatus`, история лайков
  (остаётся последний у каждого человека), события других видов, передачи файлов (`DownloadFile`,
  `UploadFile`) не медиа и звонков, строки без времени, направления или токена.
* Форматированные сообщения (код 8) хранят свой список JSON как `Info.fmtMsgContent`.

В схемах 83 и 85 те же таблицы.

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
* `ViberdbOrigin(EventID, Token, Schema, Profile)` - только сообщения не в том виде, как их хранит
  Viber: `Schema` - схема, из которой viberdb перевёл строку (69); `Profile` = 0 у сообщения, которого
  копия не видела в профиле. Нет строки - сообщение в том виде, как его хранит Viber.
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
