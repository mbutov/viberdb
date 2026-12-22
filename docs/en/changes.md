# History of versions

Releases: <https://github.com/mbutov/viberdb/releases>. Numbers in parentheses are pull requests and
issues of [the repository](https://github.com/mbutov/viberdb).

## 0.6.1 (not released yet)

* `attachments` with `--plain` fails clearly (the files are found next to a profile); `--files`
  with `--plain` warns that there are no local paths (#54).
* A closed stderr no longer stops viberdb with a panic; the snapshot copies `viber.db` and its WAL,
  not `-shm` (#54).
* Helpers of other versions are removed from the cache (#54).
* A chat is a group by `ChatInfo.Flags` too, so a group with one other member is no longer shown as
  a direct chat (#50).
* Messages with the same time keep one order: by time, then by event id (#52).
* The decrypted copy in the cache is made again when the helper or the copy format changes (#53).
* `upgrade` finds the newest release through `releases/latest`, without the GitHub API (#57).
* CI tests the export of the helper on a plain database, checks the oldest Rust (1.89) and builds
  with `--locked` (#57).
* `--max-age SECONDS` (`VIBERDB_MAX_AGE`) reuses a young decrypted copy while Viber is running;
  `chats --grep` and `contacts --grep` find phones typed with spaces or dashes; the key is found and
  the copy made in one helper run (#58).
* The release has only the viberdb files: the helper is inside them; a viberdb built from the sources
  builds its helper and no longer downloads one; `sha256sum -c SHA256SUMS` checks the release as is.
* An edited message is shown once, with the new text and `edited: true`; the edit itself is no
  longer listed as another message. A message deleted for everyone (code 72) is `deleted`, not
  `service` (#61).
* `watch` follows a running Viber (new messages, edits, reactions, deletions) and `events --after
  CURSOR` gives what came since a cursor; several agents at once share one decrypted copy (#61).
* The helper `viber_see` is now `viberdb-unsee` (it removes the SEE encryption), its sources are in
  `unsee/`; old copies under the old name are removed from the cache.
* A decrypted copy is made about 4 times faster: the snapshot is decrypted in place, so the copy is
  the original database page by page; copying the tables is kept for a driver that cannot do it.

## 0.6.0 (2026-12-22)

* macOS (Apple Silicon) and Windows (x86_64): the profile, the machine id (`IOPlatformUUID`,
  `MachineGuid`), the Viber installation and its Qt, release files for each platform (#41, #44).
* The helper is built for Linux, macOS and Windows against Qt 6.10, so it works with Viber 27 and 29;
  it takes its arguments as Unicode (paths with Cyrillic user names).
* `decrypt -o` never writes into the Viber profile and replaces an existing file only when it is an
  SQLite database or with `--force` (#45).
* Several viberdb runs at once share one decryption instead of failing (#46).
* Windows: `uninstall` from the installed command, `upgrade` rolls back on failure (#47).
* `attachments --copy-to` takes only safe file extensions (#48).
* The helper fails clearly when it cannot list the database objects and keeps the reason of a failed
  table copy (#51).
* `llms.txt` for agents (#60) and this site in English and Russian (#62).
* The binary carries its files: the helper and the documentation (`viberdb docs`); `install` puts them
  next to the command, `info` shows where the helper comes from (#66, #56).
* One release tag: the release workflow builds the helper and viberdb together; there are no separate
  helper releases any more (`helper-4` was the last) (#69).
* The directory `native/` is now `helper/` (#43).

## 0.5.0 (2026-12-21)

* `--key` must be hex; `--plain FILE --account PHONE` names the owner of a plain copy (#17, #18).
* `search` looks into the text fields of the metadata (file names, links, shared contacts, pins),
  not into JSON keys; `--meta` searches all of it (#20).
* Attachments: md5 only among files of the same size; the localized documents folder; no second
  copies with `--copy-to` (#11, #16, #19).
* The decrypted copy keeps the original schema: keys, types, views, triggers (#15, helper-3).
* Tests for both database layouts (Viber 27.x and 29.x); actions pinned to commit SHAs (#22, #23).

## 0.4.0 (2026-12-21)

* `viberdb install`, `upgrade`, `uninstall` instead of `install.sh`; it runs without installation
  (#32).
* Version tags without the `v` prefix.

## 0.3.0 (2026-12-21, tag `v0.3.0`)

* viberdb is a Rust program: one static binary, the same commands; `get-viber` reads the Viber
  package as a stream and keeps only the latest one (#28, #12, #13, #14).
* The Python version is removed.

## 0.2.0 and earlier

The Python version: the commands, the key schemes, the snapshot and the cache, `get-viber`, the
released helper `viber_see`, and the fixes of the first review (#1-#10).
