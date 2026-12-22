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
| 6 | голосовое | видели в 29.x: `Info.audio_ptt`, `Body` - номер файла |
| 7 | голосовое | |
| 8 | форматированное | видели в 29.x: `Info.fmtMsgContent`, текст в `Body` |
| 9 | ссылка | `Body` или `Info.URL`, превью в `Info` |
| 10 | контакт | `Info.Name`, `Info.PhoneNumber` |
| 11 | файл | `Info.fileInfo.FileName` |
| 15 | закреп | `Info.pin` с закреплённым текстом |
| 66 | удалённое сообщение | `Body` - номер участника |
| 72 | удалённое у всех | в него превращается сама строка сообщения: `Body` и `Info` очищены |
| 77 | служебное | без текста |
| 80 | звонок | видели в 29.x: `Info.desktop_info.call_type`, `call_status` |

Код 7 взят из протокола Viber и в тестовых данных не встречался.
Неизвестные коды выводятся как `typeN`: в 29.x встречаются ещё 0 (без текста) и 65, 67, 69 (похожие на
служебные, с `Body`).

## JSON в Info

* `fileInfo`: `FileName`, `FileSize`, `FileExt`, `FileHash` (MD5 файла в base64, помогает найти
  скачанную копию), `mediaInfo`.
* `quote`: ответ - `token` и `text` цитируемого сообщения.
* `edit`: событие - правка, `token` изменённого сообщения (или предыдущей правки). Само сообщение
  меняется на месте (новый `Body`, `Info.desktop_info.edit_token`); видели в 27.x и 29.x.
* `messageReactions`: счётчики реакций.
* `pin`: закреплённое сообщение.

## Пометки viberdb

Данные, которые viberdb сама добавляет в базу истории снимка резервной копии (`viberdb backup`, с той
версии, где он появится); в живой базе Viber и в кэше их нет.

* `ViberdbDeleted` - сообщения, удалённые в Viber после прошлого снимка. Строка сообщения в таблицах
  Viber - прежняя, с текстом и файлом; таблица её помечает: `EventID` (строка в базе снимка), `Token`,
  `NoticedAt` (мс от эпохи, когда viberdb заметила удаление), `DeletedFor` (`everyone` - удалено у всех,
  `me` - пропало из профиля: удалено у себя или чат очищен).
* У записей помеченных сообщений есть поля `deleted_in_viber` (местное время `NoticedAt`) и
  `deleted_for`; у остальных записей этих полей нет.
