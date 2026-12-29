# Keys of viber.db

`viber.db` is encrypted with SQLite SEE (AES-OFB, see below); Viber sets the
key as `PRAGMA hexkey='<hex>'`, and viberdb decrypts the pages with its own
code.
`config.db` next to the account directories is not encrypted.
Its `Accounts.DeviceKey` is not a database key: it is the credential of the
device for the Viber servers, never print or share it.
`<phone>/data.db` (cache and settings) is plain SQLite in Viber 27.3; in a
profile created by a 2025 build it was encrypted with the username key.

Two schemes are known; `viberdb` tries `--key`, then them in this order, and
takes the first key under which page 1 starts with `SQLite format 3`.

## machine-id (Viber 27.x and 29.x)

Inputs: the machine id of the machine where Viber wrote the database and
`Accounts.TimeStamp` from `config.db`.
The machine id is taken as the system stores it:

| System | Machine id | Example form |
| --- | --- | --- |
| Linux | `/etc/machine-id` | 32 hex digits, lower case |
| macOS | `IOPlatformUUID` (`ioreg -rd1 -c IOPlatformExpertDevice`) | upper case, with dashes |
| Windows | `HKLM\SOFTWARE\Microsoft\Cryptography\MachineGuid` without `{`, `}`, `-` and `/` | 32 hex digits, lower case |

```text
A = machine_id[0:30] zero-padded to 30 bytes + "0987654321" + str(timestamp)
B = "0987654321" + str(timestamp) + machine_id[-30:] padded to 30 bytes
key = sha256( hex( sha1(A)[-15:] + sha1(B)[:5] ) )      # 64 hex chars
```

The same formula is used by Windows tools for Viber.
It opens databases of current builds: Linux 27.3.0.2 and 29.7.0.15, macOS
29.9.2, Windows 29.9.2 (Viber for Windows removes `{`, `}`, `-` and `/` from
the GUID and keeps its case: in upper case it does not work). The encryption is the same everywhere: a copy from any of them opens
on Linux with the right machine id.

A profile copied to another machine opens only with the original
machine-id: keep it as `<copy>/machine-id` or pass `--machine-id`.
viberdb tries the value as given and, when it has `{`, `}`, `-` or `/`, also
without them: a MachineGuid copied from the registry with the dashes works,
and an `IOPlatformUUID` of macOS keeps its dashes.
`Accounts.TimeStamp` changes when the account is activated again, so the
`config.db` must come from the same profile as `viber.db`.

## username (older builds)

```text
key = hex( "aes128:" + reversed(login name) )     # "alice" -> "aes128:ecila"
```

The login name is the owner of the profile directory, `--user` or `$USER`.
It opened a profile created by a 2025 build of Viber.

On Windows the same formula takes the SID of the Windows user instead of the
login name (`S-1-5-21-...`; `whoami /user` prints it): a new profile of Viber
21.6-26.0 gets this key, and the database keeps it after updates to 27.x and
29.x (checked with a profile of 21.6 updated to 27.3 and 29.9.2). On Windows
viberdb tries the SID of the current user by itself; for a copy from another
machine give the SID of its user with `--user S-1-5-21-...`.

## Encryption of the pages

* The AES key is the hexkey as bytes: without a prefix AES-128 with its first
  16 bytes (the machine-id scheme); after `aes128:` or `aes256:` the bytes
  that follow, repeated up to 16 or 32 (the username scheme).
* Each page is encrypted with AES-OFB over `page_size - reserve` bytes; the
  reserve (byte 20 of the header, 12 in Viber) holds the nonce of the page,
  in the clear and new on every write. IV = page number (4 bytes,
  little-endian) + the 12 bytes of the nonce. There is no MAC.
* On page 1 the bytes 16-23 (page size, versions, reserve, payload
  fractions) stay in the clear; `SQLite format 3` in bytes 0-15 and the
  bytes from 24 on (the change counter included) are encrypted.
* The WAL keeps its headers and checksums in the clear; its pages are
  encrypted like those of the file, and the checksums cover the encrypted
  bytes.
* The nonce tells viberdb which pages changed: the decrypted copy keeps the
  nonce of every page, and a page with the same nonce is the same page.
* A database Viber encrypted in place keeps the reserve of the open one,
  mostly 0: the nonce is the first min(reserve, 12) bytes of the reserve
  padded with zeros (reserve 0: IV = page number + 12 zero bytes), and it
  does not change between writes. For such a database and for an open one
  viberdb keeps the hash (XXH64) of every live page next to the copy
  (`<phone>.db.pages`) and compares hashes instead of nonces.
* An open database needs no key: `info` shows `key_scheme` `plain`.

## When nothing fits

* A wrong key is not an error of SQLite here: viberdb tries every scheme and
  reports "no key opened" with the schemes it tried.
* Run `viberdb info` to see the account, the machine-id source and the
  schemes tried.
* A copy made while the machine had another machine-id (OS reinstalled)
  needs that old machine-id.
* "config.db ... has no activation time of the account": `config.db` was made anew or damaged and has no
  record of the account; viberdb found the database by its directory. Put the `config.db` of the same time as
  `viber.db` into the profile (a copy of it), or pass the key with `--key`. A database with the username key needs
  only `--user`.
* `--key HEX` passes a key found by other means.
* Another way, not part of this project, is to intercept the key inside a
  running Viber with `LD_PRELOAD`.
