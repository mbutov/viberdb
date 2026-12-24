# Implementation Plan: Continuous backup

**Branch**: `018-continuous-backup` | **Spec**: [spec.md](spec.md)

## Summary

`backup DIR --follow` is a loop in `cmd/backup_follow.rs` around the run of `backup DIR` as it is: a
look at the live files of the accounts every 2 s (a stat of `viber.db` and its WAL, as `watch`), and
after a change an update of the copy, at most once per `--every` seconds (default 60) and at the
latest `--every` after the change. `install --service backup DIR` writes the settings into
`config.toml` (`[backup]`) and a user service of the platform that runs `viberdb backup --follow`.

## Technical Context

- No new dependency, no new kind of cache: the update is `backup::run` (lock of the copy, commit by
  one rename), so FR-003 and FR-004 hold already: a stop in the middle leaves the previous copy, a
  second writer gets "another viberdb is working on the backup" (the follower reports it once and
  tries again after `--every`).
- The state compared is the one taken before the update started: what Viber writes during an update
  is a change for the next one.
- The accounts are read from `config.db` again only when its state changed (it is read whole).
- A gentle stop (`base/interrupt.rs`): after `gentle_stop()` the first SIGINT, SIGTERM, SIGHUP (on
  Windows the console events) only sets a flag; the loop then writes the changes not yet in the copy
  and exits with 0. A second signal ends the process at once (the copy stays as before the update).
  The handler touches atomics only.
- Records of updates that wrote something (`bytes > 0`) go to stdout; a problem goes to stderr once
  until an update succeeds again (absent profile, a disk that went away, a busy lock).
- Idle cost: a stat of 4 files every 2 s and a wake-up every 200 ms to see a stop request.

## Service (phase 2)

- `config.toml`, table `[backup]`: `dir`, `every` (seconds, default 60). `backup --follow` without
  `DIR` takes `dir` from it; `install --service backup DIR` writes them, `uninstall` removes the table.
- Linux: `~/.config/systemd/user/viberdb-backup.service` (`ExecStart=<viberdb> backup --follow`,
  `Restart=on-failure`, `WantedBy=default.target`), `systemctl --user daemon-reload` and
  `enable --now`; the user manager starts with the first session of the user, no linger; the log is
  the journal (`journalctl --user -u viberdb-backup`).
- macOS: `~/Library/LaunchAgents/io.github.mbutov.viberdb.backup.plist` (`RunAtLoad`, `KeepAlive`
  on a failed exit, stderr into `~/Library/Logs/viberdb-backup.log`), `launchctl bootstrap gui/<uid>`.
- Windows: a task at logon of the user (`schtasks /Create /SC ONLOGON`, no admin rights for the own
  user) that runs viberdb without a console window, the log a file next to the cache
  (`--log FILE`); how the window is avoided (a detached child with `CREATE_NO_WINDOW`, as
  `__check-update`, or a task definition with `Hidden`) is checked live.
- `--dry-run` prints the definition and the commands; `info` has `service` (platform, file, dir,
  running).
- The binary the service runs is the installed one (`install`), not a binary from the npm cache.

## Constitution Check

- I (read only): the follower reads the profile as `backup` does; it writes only the copy and the
  cache.
- "A process appears only if a requirement cannot be met without it": the requirement is in the
  spec (a message deleted between two runs from cron is lost: the deletion journal keeps no text);
  the owner accepted it (Clarifications).
- II (privacy): no network; the log has no texts of messages.

## Tests

- Unit: when an update is due (`Pace`), `--every` limits, the gentle stop (`base/interrupt.rs`).
- `tests/backup.rs`: with `--follow --every 1` a message written and deleted is in the copy, marked;
  nothing is written while Viber does not write; with `--every 3600` a SIGTERM writes the change not
  yet in the copy and exits 0; the options.
- Phase 2: the service files of each platform from `--dry-run` in CI; the registration live.
