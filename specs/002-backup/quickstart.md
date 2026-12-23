# Quickstart: checking the backup

## Without Viber (synthetic data)

1. `cargo test` - unit tests of `src/history.rs`, `src/migrate.rs`, `src/manifest.rs` and the scenarios of
   `tests/backup.rs` on a synthetic encrypted profile: first backup, repeated run without changes (nothing
   is written to `DIR`), new message, deleted for me and for everyone, the period rule after a "reinstall",
   community cleanup, reactions, group membership, files and avatars, `--check`, `--repair`, interrupted
   run, lock, modes, `--backup` for the reading commands, migration 69 -> 83.

## With live profiles (owner, before the merge)

Do not copy anything from the output into tasks and PRs (constitution, II).

| Machine | Viber | What to do |
| --- | --- | --- |
| work machine, Linux | 27.3 (69) | `mkdir ~/vbk && viberdb backup ~/vbk`; `viberdb --backup ~/vbk info`, `chats`, `messages <chat> --last 20`, `search <word>` - compare with the same commands without `--backup` |
| same | | a second `backup ~/vbk` right away: time (SC-002, up to 10 s), `find ~/vbk -newer ~/vbk/viberdb-backup.json` is empty |
| same | | `viberdb backup --check ~/vbk` - exit code 0; `sqlite3 ~/vbk/<phone>/history-1.db 'pragma integrity_check'` |
| laptop, Linux | 29.7 (83) | the same; the 69 backup of the work machine on the laptop: `backup DIR` with the laptop profile - migration 69 -> 83 (`previous/`, `info --backup` shows the migration) |
| Windows VM | 29.9.2 (85) | `backup` while Viber is running, delete a message for me and for everyone, `backup` again: marks `me`, `everyone` |
| Mac mini | 29.9.2 (85) | profile from an archive with `--profile` and `--machine-id`: the backup is made (rescue of an old archive) |

Check separately:

- modes: `find DIR ! -perm 600 -type f`, `find DIR ! -perm 700 -type d` is empty (Linux, macOS);
- `--check` after damaging one backup file: exit code 1, the path in stderr;
- `--no-files` on a large profile: time of the first backup;
- the number of `missing_files` vs `viberdb attachments <chat> --missing`.
