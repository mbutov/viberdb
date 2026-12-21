# viberdb

[English version](README.md)

Доступ из командной строки, только на чтение, к локальной базе Viber Desktop
для Linux: чаты, сообщения, контакты и полученные файлы.

Viber хранит историю в `~/.ViberPC/<телефон>/viber.db` - это база SQLite,
зашифрованная SQLite SEE.
`viberdb` вычисляет ключ, открывает снимок базы драйвером SQLite из поставки
самого Viber и работает с расшифрованной копией.
Рабочая база запущенного Viber не открывается и не изменяется.

## Что нужно

* Linux с установленным Viber Desktop (`/opt/viber` или `--viber-dir`): его
  `plugins/sqldrivers/libqsqlite.so` - единственный код, который может
  расшифровать базу.
  Проверено с Viber 27.3 и 29.7.
* Python 3.9 или новее, только стандартная библиотека.
* `g++` и заголовки Qt 6 из дистрибутива (Arch `qt6-base`, Debian/Ubuntu
  `qt6-base-dev`) для небольшой вспомогательной программы.
  Она собирается сама при первом запуске в `~/.cache/viberdb/bin/`.

## Как пользоваться

```bash
bin/viberdb info                          # профиль, аккаунт, схема ключа
bin/viberdb chats --limit 20              # чаты, сначала новые
bin/viberdb messages "Семья" --last 50
bin/viberdb messages +375291234567 --since 2026-08-01
bin/viberdb search "счёт" --chat 23
bin/viberdb attachments 23 --copy-to ./files
bin/viberdb --format json messages 23 > chat.jsonl
bin/viberdb sql "select count(*) from Events"
bin/viberdb decrypt -o viber-plain.db     # обычная копия SQLite для других программ
```

Чат задаётся номером, точным названием, уникальной частью названия или, для
личного чата, номером телефона собеседника.
Время местное, `ГГГГ-ММ-ДД[ ЧЧ:ММ[:СС]]`.
Форматы вывода: `text` (по умолчанию), `tsv`, `json` (JSON Lines).

`bin/viberdb` запускает пакет прямо из рабочей копии репозитория.
Его можно добавить в `PATH` ссылкой: `ln -s "$PWD/bin/viberdb" ~/.local/bin/`.

## Профили

`viberdb` читает вашу собственную историю Viber.

* По умолчанию берётся профиль текущего пользователя, `~/.ViberPC`.
* Если ваша история лежит в профиле другой учётной записи на этой же машине,
  укажите его: `--profile /home/<пользователь>/.ViberPC` (нужен доступ на
  чтение).
* Если ваша история на другой машине, скопируйте профиль оттуда и укажите
  копию: `--profile КАТАЛОГ`.
  Ключ зависит от `/etc/machine-id` машины, на которой Viber записал базу,
  поэтому положите этот файл в копию как `КАТАЛОГ/machine-id` или передайте
  `--machine-id`.
  На машине, где запускается `viberdb`, Viber всё равно должен быть
  установлен.

Что скопировать с другой машины:

```bash
mkdir -p copy/<phone>
scp host:.ViberPC/config.db copy/
scp host:.ViberPC/<phone>/viber.db copy/<phone>/
scp host:.ViberPC/<phone>/viber.db-wal copy/<phone>/
ssh host cat /etc/machine-id > copy/machine-id
# по желанию: полученные файлы и миниатюры
rsync -a host:Documents/ViberDownloads/ copy/ViberDownloads/
rsync -a host:.ViberPC/<phone>/Thumbnails/ copy/<phone>/Thumbnails/
```

## Приватность

Расшифрованные копии содержат всю историю переписки.
Кэш `~/.cache/viberdb/<телефон>.db` создаётся с правами 600 и обновляется
только при изменении `viber.db`; удалите его, когда он не нужен.

## Документация

Документация для агентов и подробности - на английском:

* `AGENTS.md` - как агентам пользоваться утилитой и менять её.
* `docs/keys.md` - как вычисляется ключ.
* `docs/schema.md` - таблицы и коды базы Viber.

## Лицензия

[MIT](LICENSE)
