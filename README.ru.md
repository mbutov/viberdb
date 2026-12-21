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

* Драйвер SQLite из Viber Desktop (`plugins/sqldrivers/libqsqlite.so`) и
  библиотеки Qt к нему: только этот код может расшифровать базу.
  Либо Viber установлен (`/opt/viber` или `--viber-dir`), либо
  `viberdb get-viber` скачивает последний `.deb` с CDN Viber (около 150 МБ)
  и распаковывает только эти библиотеки (около 50 МБ) в
  `~/.cache/viberdb/viber/`; сам `.deb` остаётся там же.
  Установленный Viber используется в первую очередь.
  Проверено с Viber 27.3 и 29.7; драйвер 29.7 открывает и базы 27.3.
* Python 3.9 или новее, только стандартная библиотека.
* На x86_64 ничего компилировать не нужно: небольшая вспомогательная
  программа `viber_see` скачивается при первом запуске из
  [релизов](https://github.com/mbutov/viberdb/releases) этого репозитория и
  сверяется с sha256 из `native/prebuilt.json`.
  Её собирает из `native/viber_see.cpp` workflow
  `.github/workflows/helper.yml` и подписывает происхождение сборки
  (`gh attestation verify <файл> --repo mbutov/viberdb`).
* Только если скачать нельзя, на другой архитектуре или после изменения
  `native/viber_see.cpp` программа собирается на месте: для этого нужны
  `g++` и заголовки Qt 6 из дистрибутива (Arch `qt6-base`, Debian/Ubuntu
  `qt6-base-dev`).
  `viberdb build-helper` собирает её на месте принудительно.

## Как пользоваться

```bash
bin/viberdb get-viber                     # только если Viber не установлен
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
  На машине, где запускается `viberdb`, Viber должен быть установлен или
  скачан командой `viberdb get-viber`.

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

Библиотеки Viber скачиваются с CDN Viber на машине пользователя; в
репозитории их нет, и они не распространяются.

## Лицензия

[MIT](LICENSE)
