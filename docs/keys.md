# Keys of viber.db

`viber.db` is encrypted with SQLite SEE (codec `see`, AES).
The Qt SQLite driver shipped with Viber
(`/opt/viber/plugins/sqldrivers/libqsqlite.so`) contains SEE and accepts the
key as `PRAGMA hexkey='<hex>'`.
`config.db` next to the account directories is not encrypted.
Its `Accounts.DeviceKey` is not a database key: it is the credential of the
device for the Viber servers, never print or share it.
`<phone>/data.db` (cache and settings) is plain SQLite in Viber 27.3; in a
profile created by a 2025 build it was encrypted with the username key.

Two schemes are known; `viberdb` tries them in this order and checks each
with `SELECT count(*) FROM sqlite_master`.

## machine-id (Viber 27.x and 29.x)

Inputs: `/etc/machine-id` of the machine where Viber wrote the database and
`Accounts.TimeStamp` from `config.db`.

```text
A = machine_id[0:30] zero-padded to 30 bytes + "0987654321" + str(timestamp)
B = "0987654321" + str(timestamp) + machine_id[-30:] padded to 30 bytes
key = sha256( hex( sha1(A)[-15:] + sha1(B)[:5] ) )      # 64 hex chars
```

The same formula is used by Windows tools for Viber.
On Linux it opens databases of current builds (checked with 27.3.0.2 and
29.7.0.15).

A profile copied to another machine opens only with the original
machine-id: keep it as `<copy>/machine-id` or pass `--machine-id`.
`Accounts.TimeStamp` changes when the account is activated again, so the
`config.db` must come from the same profile as `viber.db`.

## username (older builds)

```text
key = hex( "aes128:" + reversed(login name) )     # "alice" -> "aes128:ecila"
```

The login name is the owner of the profile directory, `--user` or `$USER`.
It opened a profile created by a 2025 build of Viber.

## When nothing fits

* `PRAGMA hexkey` accepts any key: a wrong key shows up only on the first
  read, as "file is not a database".
* The same error comes when Qt loads the SQLite driver of the system instead
  of the one shipped with Viber: the system driver has no SEE and ignores
  `hexkey`.
  `viberdb` sets `QT_PLUGIN_PATH=<viber>/plugins` for its helper; own code
  must do the same.
* Run `viberdb info` to see the account, the machine-id source and the
  schemes tried.
* A copy made while the machine had another machine-id (OS reinstalled)
  needs that old machine-id.
* `--key HEX` passes a key found by other means.
* Another way, not part of this project, is to intercept the key inside a
  running Viber with `LD_PRELOAD`.
