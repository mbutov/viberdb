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
- [ ] T005 Live: a test chat in the VM, a message deleted within two minutes is in the copy; CPU
  while Viber is idle

## Phase 2: the service (US2, FR-005-FR-008)

- [x] T006 `config.toml` `[backup]` (`dir`, `every`); `backup --follow` without `DIR`
- [x] T007 `install --service backup DIR [--dry-run]`: systemd user unit, LaunchAgent, task at logon;
  `uninstall` stops and removes it; `--log FILE` for Windows
- [x] T008 `info`: `service`
- [x] T009 Tests of the service definitions; docs en/ru, `llms.txt`, `llms.ru.txt`, `changes.md`
- [ ] T010 Live: Linux, macOS, Windows (no console window)
