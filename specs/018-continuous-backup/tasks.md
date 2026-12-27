# Tasks: Continuous backup

## Phase 1: `backup DIR --follow` (US1, FR-001-FR-004, FR-009)

- [x] T001 `base/interrupt.rs`: the gentle stop (first interruption a request, a second one ends the
  process); the handler touches atomics only
- [x] T002 `cmd/backup_follow.rs`: the loop (looks every 2 s, the pace of updates, the accounts read
  again when `config.db` changed, problems once, the last changes on a stop); `--follow`, `--every`
  in `cmd/backup.rs`; unit tests
- [x] T003 `tests/backup.rs`: a message deleted soon after it came stays marked; nothing written
  while Viber is idle; SIGTERM writes the pending change; the options
- [x] T004 Docs en/ru, `llms.txt`, `llms.ru.txt`, `changes.md`
- [x] T005 Live (Windows VM, Viber 29.11, schema 86, 2026-12-24): a message sent in the test chat was
  in the copy 10 s later; deleted for myself a minute after it came, it stayed in the copy with
  `deleted_in_viber` and `deleted_for=me`. Viber writes all the time, so with `--every 15` the copy
  was rewritten every 15 s (0.7 MB here) without new messages; a cheaper update is #191.

## Phase 2: the service (US2, FR-005-FR-008)

- [x] T006 `config.toml` `[backup]` (`dir`, `every`); `backup --follow` without `DIR`
- [x] T007 `install --service backup DIR [--dry-run]`: systemd user unit, LaunchAgent, task at logon;
  `uninstall` stops and removes it; `--log FILE` for Windows
- [x] T008 `info`: `service`
- [x] T009 Tests of the service definitions; docs en/ru, `llms.txt`, `llms.ru.txt`, `changes.md`
- [x] T010 Live: Linux, macOS, Windows (no console window). Windows done 2026-12-24: the first try
  failed (`--` in an XML comment, fixed in #190); then the task ran in the session of the user, no
  window on 40 screenshots 0.25 s apart, it started again after a reboot at logon, `info` showed
  `running: true`, `uninstall --service` removed the task, the file and `[backup]`. macOS done 2026-12-25 on the
  Mac mini (master build): `install --service backup DIR --every 20` loaded the LaunchAgent, `info` showed
  `running: true`, a message from the other account was in the copy 2 s after it came and stayed there
  marked `deleted_for: everyone` after it was deleted for everyone; `uninstall --service` unloaded the agent,
  removed the plist and `[backup]`; the process ends about 0.3 s after `bootout` (the log says `stopped`),
  so `uninstall` now waits for that end. Linux done 2026-12-27 on the laptop (29.7): the service installed by
  `install --service backup` on 2026-12-25 runs (`info`: `running: true`, enabled at logon); a message from
  the VM was in the copy 24 s after it came, the next one 60 s after (the minimum interval), and a message
  deleted for everyone stayed in the copy with its text, `deleted_in_viber` and `deleted_for: everyone`.
  `uninstall --service` was not run there, to keep the owner's service.
