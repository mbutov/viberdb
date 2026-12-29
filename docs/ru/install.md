---
title: "Установка viberdb"
description: "Установка viberdb на Linux, macOS (Apple Silicon) и Windows: один файл, npm или cargo; проверка скачанного, новые версии, поддерживаемые версии Viber."
---

# Установка

viberdb - один бинарник из [релизов](https://github.com/mbutov/viberdb/releases). Он работает и без
установки: скачали, запустили, удалили.

!!! example "Или напишите агенту с терминалом (Claude Code, Codex, Gemini CLI)"
    ```text
    Установи viberdb по инструкции https://mbutov.github.io/viberdb/ru/llms.txt и подключи его скилл.
    ```

    Агент скачает бинарник для своей платформы, сделает его командой и подключит скилл.

Последний релиз:

- [Linux x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64)
- [macOS Apple Silicon](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64)
- [Windows x86_64](https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe)

=== "Linux"

    ```bash
    curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-linux-x86_64
    chmod +x viberdb
    ./viberdb info
    ```

=== "macOS"

    ```bash
    curl -fsSLo viberdb https://github.com/mbutov/viberdb/releases/latest/download/viberdb-macos-arm64
    chmod +x viberdb
    ./viberdb info
    ```

=== "Windows"

    ```powershell
    curl.exe -fsSLo viberdb.exe https://github.com/mbutov/viberdb/releases/latest/download/viberdb-windows-x86_64.exe
    .\viberdb.exe info
    ```

Чтобы пользоваться им как командой:

```bash
./viberdb install        # в ~/.local/bin (Windows: %LOCALAPPDATA%\Programs\viberdb) или --dir КАТАЛОГ
viberdb upgrade          # последний релиз со сверкой sha256 (--version X.Y.Z - другой)
viberdb uninstall        # удаляет команду и кэш с расшифрованными копиями (--keep-cache оставляет кэш)
```

`install` ещё кладёт ярлык "viberdb" туда, где система показывает программы (меню Пуск на Windows,
`~/Applications` на macOS, меню приложений рабочего стола на Linux): он открывает
[веб-интерфейс](web.md) истории; `uninstall` его убирает. На Windows его же открывает двойной
щелчок по скачанному `viberdb-windows-x86_64.exe`, без установки; `viberdb` без команды в терминале
подсказывает `viberdb web`. `install` и `upgrade` в конце говорят, как открыть историю; первая команда в
терминале говорит это один раз.

На Windows `install` добавляет `%LOCALAPPDATA%\Programs\viberdb` в PATH пользователя (не в системный
PATH), если его там ещё нет: терминалы, открытые после этого, находят `viberdb`, тот, в котором шла
установка, - нет. `uninstall` убирает эту запись. Каталог из `--dir` не добавляется: об этом скажет
замечание.

После работы без установки удалите и кэш: `./viberdb uninstall && rm viberdb`.

С Node.js 18 или новее бинарник принесёт npm (пакет [`viberdb`](https://www.npmjs.com/package/viberdb)
запускает бинарник своей платформы, который приходит необязательной зависимостью; при установке ничего не
запускается):

```bash
npx viberdb info                 # один раз, без установки
npm install -g viberdb           # командой viberdb; обновление: npm update -g viberdb
```

viberdb из npm обновляет npm: `viberdb upgrade` говорит об этом и ничего не меняет, а строка о новой
версии называет `npx viberdb@latest` и `npm update -g viberdb`.


На других архитектурах соберите сами: `cargo install --git https://github.com/mbutov/viberdb`
(Rust 1.89 или новее и компилятор C).

## Проверка скачанного

Бинарники пока не подписаны ([#154](https://github.com/mbutov/viberdb/issues/154)). В каждом релизе есть
`SHA256SUMS` и подтверждение сборки от GitHub (build provenance): оно доказывает, что файл собран
процессом выпуска этого репозитория из коммита метки.

```bash
curl -fsSL https://github.com/mbutov/viberdb/releases/latest/download/SHA256SUMS   # строка своей платформы
sha256sum viberdb                                   # macOS: shasum -a 256 viberdb; Windows: Get-FileHash viberdb.exe
gh attestation verify viberdb --repo mbutov/viberdb # нужен GitHub CLI
```

Пакеты npm публикует тот же процесс, с подтверждением происхождения npm (видно на странице пакета).

Windows и macOS предупреждают о неподписанном бинарнике, скачанном браузером (на нём метка загрузки из
интернета); `curl`, npm и `viberdb upgrade` такой метки не ставят:

- Windows: SmartScreen пишет "Система Windows защитила ваш компьютер": "Подробнее", затем "Выполнить в
  любом случае". Или снимите метку: `Unblock-File viberdb.exe`.
- macOS может отказаться открывать файл. Снимите метку: `xattr -d com.apple.quarantine viberdb` или
  разрешите запуск в "Системных настройках", "Конфиденциальность и безопасность", "Всё равно открыть",
  после первой попытки. Браузер ещё и снимает право на запуск: `chmod +x viberdb`.

## Новые версии

Раз в 7 дней команда запускает в фоне проверку нового релиза: спрашивает у GitHub, куда ведёт
`releases/latest`, как это делает `upgrade`, и ничего не отправляет о пользователе и истории. Сама
команда её не ждёт. Когда вышел новый релиз, следующие команды пишут в stderr одну строку, пока вы не
обновитесь:

```text
viberdb: version 0.9.0 is out (this is 0.8.0); update: viberdb upgrade
```

`info` показывает проверку в поле `update`: включена ли она, период, файл настроек, последний
найденный релиз. Период задаётся в `config.toml` (`~/.config/viberdb/` или `$XDG_CONFIG_HOME/viberdb/`
на Linux, `~/Library/Application Support/viberdb/` на macOS, `%APPDATA%\viberdb\` на Windows;
`VIBERDB_CONFIG` называет другой файл); записывает его только `install --service` (таблицу `[backup]`):

```toml
[update]
# дней между проверками; 0 выключает проверку
check_days = 7
```

`VIBERDB_NO_UPDATE_CHECK=1` выключает проверку, что бы ни было в настройках. `docs`, `install`,
`upgrade` и `uninstall` не проверяют и строку не пишут.
## Что нужно

* Профиль Viber: этой машины или копия профиля с другой машины (см. [Профили и копии](profiles.md)).
* Больше ничего: ни сам Viber, ни его библиотеки, ни сеть не нужны. Бинарник расшифровывает базу своим
  кодом и несёт свою документацию; `install` кладёт документацию в `~/.local/share/viberdb` (Windows:
  рядом с `viberdb.exe`).

viberdb читает базы Viber с 13.3 по 29.7 на Linux, с 18.6 по 29.9.2 на macOS и с 13.9 по 29.11 на
Windows, (проверено на живых профилях; какие форматы - в таблице версий). Базы Windows Viber с 13.9 по
27.3 изучены по версиям: их схемы и переходы - на странице [Версии Viber](versions.md). Профиль
Windows, созданный Viber 21.6-26.0, сохраняет ключ из SID пользователя Windows и после обновлений до
29.x: viberdb сама пробует SID текущего пользователя, а для копии с другой машины нужен `--user <SID>`
(см. [Ключи](keys.md)).
