# Contract: командная строка

Изменения интерфейса `watch` и `events`. Остальные команды не меняются, кроме поля `deleted` в
`info.sync_report` (число удалений, записанных сверкой этого запуска).

## События

- `message`, `edited`, `reaction` - как раньше; `edited` также у записи звонка, которую Viber изменил
  после звонка (29.x, код 80): текущая запись звонка с `edit_of` = её `token` (FR-012).
- `deleted`: `event`, `cursor`, `time`, `ts` (когда замечено), `chat_id`, `chat`, `type` = `deleted`,
  `token`, `deleted_for` (`everyone` или `me`); текста нет.

## Курсор

- Вид: `EVENT.REACTION.DELETION`, три неотрицательных целых через точку, например `141146.1908.12`.
- Курсор другого вида (`141146.1908`, `141146`, `x`) в `events --after` и `watch --since` - код 1:
  `viberdb: bad cursor '<текст>': a cursor is EVENT.REACTION.DELETION, three numbers from events or watch`.
- Курсор впереди истории - предупреждение
  `viberdb: the cursor is ahead of the history (<части>): another account or an older database; going on from the current end`,
  события с текущего конца, код 0.
- Позиция удалений курсора старше хранимых записей - предупреждение
  `viberdb: deletions before <время> are no longer kept (30 days, 100000 records); earlier ones are missed`.
- Отметка разрыва после курсора - предупреждение
  `viberdb: the cache was built anew at <время>: deletions before it may be missed`.

## `watch`

```text
viberdb watch [--chat CHAT]... [--reactions] [--since CURSOR|AGE|TIME] [--interval SECONDS]
```

- `--interval`: 0.2-60, по умолчанию 2; вне пределов - код 1
  `viberdb: --interval must be between 0.2 and 60 seconds`.
- События: `message`, `edited`, `reaction` (с `--reactions`), `deleted`; по одной строке.
- stderr: `viberdb: building the cache of the account (once)` перед первой сборкой кэша;
  `viberdb: watching from cursor <курсор>; Ctrl+C stops`; предупреждения курсора и разрыва;
  `viberdb: <причина>; events lag behind (cache of <время>)` - один раз за отставание дольше 30 с,
  затем `viberdb: caught up`; `viberdb: <ошибка> (trying again)` - один раз на серию ошибок.
- Завершение: Ctrl+C; закрытый stdout - код 0; каталог кэша удалён - код 1
  `viberdb: the cache <путь> was removed (uninstall?); stopping` (так же `events --wait`).
- `--plain` - код 1: `viberdb: watch follows a Viber profile; a plain copy does not change (events --after reads it)`.

## `events`

```text
viberdb events [--after CURSOR] [--chat CHAT]... [--reactions] [--limit N] [--wait SECONDS] [--interval SECONDS]
```

- Без `--after`: только текущий курсор.
- `--after`: события после курсора, включая удаления из журнала; последняя строка - курсор
  (`{"event":"cursor","cursor":"E.R.D"}`; в TSV - `cursor E.R.D` в stderr).
- `--limit N`: не больше N событий; курсор - после последнего выведенного.
- `--wait SECONDS`: 0-120 (по умолчанию 0; вне пределов - код 1); если после курсора ничего нет,
  ждать до SECONDS секунд первого события, проверяя файлы раз в `--interval`; без событий за срок -
  только курсор. С `--plain` не ждёт.
- `--plain`: события по копии, без удалений; часть удалений курсора остаётся прежней.

## TSV

События `watch` и `events` в TSV - с постоянными столбцами: `event`, `cursor`, столбцы записи
сообщения, `edit_of`, `deleted_for`.
