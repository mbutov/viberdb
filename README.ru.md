# viberdb

[English version](README.md)

Доступ из командной строки, только на чтение, к локальной базе Viber Desktop
для Linux: чаты, сообщения, контакты и полученные файлы.

Viber хранит историю в `~/.ViberPC/<телефон>/viber.db` - это база SQLite,
зашифрованная SQLite SEE.
`viberdb` вычисляет ключ, открывает снимок базы драйвером SQLite из поставки
самого Viber и работает с расшифрованной копией.
Рабочая база запущенного Viber не открывается и не изменяется.

## Установка

viberdb - один статический бинарник (x86_64 Linux) из
[релизов](https://github.com/mbutov/viberdb/releases).
Он работает и без установки:

```bash
curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
chmod +x viberdb
./viberdb info
./viberdb uninstall && rm viberdb   # в конце: удаляет кэш с расшифрованными копиями
```

Чтобы пользоваться им как командой:

```bash
./viberdb install        # копирует себя в ~/.local/bin (или --dir КАТАЛОГ)
viberdb upgrade          # последний релиз со сверкой sha256 (--version vX.Y.Z - другой)
viberdb uninstall        # удаляет команду и ~/.cache/viberdb (--keep-cache - оставить кэш)
```

Если Viber не установлен, один раз запустите `viberdb get-viber`.
На других архитектурах соберите сами: `cargo install --git https://github.com/mbutov/viberdb`.

## Что нужно

* Драйвер SQLite из Viber Desktop (`plugins/sqldrivers/libqsqlite.so`) и
  библиотеки Qt к нему: только этот код может расшифровать базу.
  Либо Viber установлен (`/opt/viber` или `--viber-dir`), либо
  `viberdb get-viber` скачивает последний `.deb` с CDN Viber (около 150 МБ)
  и распаковывает только эти библиотеки (около 50 МБ) в
  `~/.cache/viberdb/viber/`; хранится только последний пакет.
  Установленный Viber используется в первую очередь.
  Проверено с Viber 27.3 и 29.7; драйвер 29.7 открывает и базы 27.3.
* На x86_64 больше ничего не нужно: `viberdb` - один статический бинарник,
  а небольшая вспомогательная программа `viber_see` (она загружает драйвер
  Viber) скачивается при первом запуске из
  [релизов](https://github.com/mbutov/viberdb/releases) этого репозитория и
  сверяется с sha256 из `native/prebuilt.json`.
  Оба собирают workflow `.github/workflows/release.yml` и `helper.yml` и
  подписывают происхождение сборки
  (`gh attestation verify <файл> --repo mbutov/viberdb`).
* Только если скачать нельзя, на другой архитектуре или после изменения
  `native/viber_see.cpp` вспомогательная программа собирается на месте: для
  этого нужны `g++` и заголовки Qt 6 из дистрибутива (Arch `qt6-base`,
  Debian/Ubuntu `qt6-base-dev`).
  `viberdb build-helper` собирает её на месте принудительно.
* Чтобы собрать сам viberdb (нет релиза для этой машины или разработка):
  Rust 1.85 или новее и компилятор C (`cargo build --release`).

## Как пользоваться

```bash
viberdb get-viber                     # только если Viber не установлен
viberdb info                          # профиль, аккаунт, схема ключа
viberdb chats --limit 20              # чаты, сначала новые
viberdb messages "Семья" --last 50
viberdb messages +375291234567 --since 2026-08-01
viberdb search "счёт" --chat 23
viberdb attachments 23 --copy-to ./files
viberdb --format json messages 23 > chat.jsonl
viberdb sql "select count(*) from Events"
viberdb decrypt -o viber-plain.db     # обычная копия SQLite для других программ
```

Чат задаётся номером, точным названием, уникальной частью названия или, для
личного чата, номером телефона собеседника.
Время местное, `ГГГГ-ММ-ДД[ ЧЧ:ММ[:СС]]`.
Форматы вывода: `text` (по умолчанию), `tsv`, `json` (JSON Lines).

Из рабочей копии репозитория: `cargo run --release -- <команда>`.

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
