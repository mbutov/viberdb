# Tasks: Check for a new release

- [x] T001 `base/config.rs`: path (`VIBERDB_CONFIG`, config base of the platform), reading, errors by
  line; unit tests
- [x] T002 `setup/update.rs`: the mark, due (period, retry after a failure, a clock set back), the
  notice, the check with a lock; unit tests
- [x] T003 `cli`: `__check-update` (hidden), the detached child, the line on stderr and a config
  warning; not for `docs`, `install`, `upgrade`, `uninstall`; the MCP server only starts the check
- [x] T004 `info`: `update` (check, check_days, config, checked, latest, newer); golden outputs
- [x] T005 `.cargo/config.toml`: no requests from tests
- [x] T006 Docs en/ru (new versions, privacy), `llms.txt`, `llms.ru.txt` (agents tell the user once),
  `changes.md`, `AGENTS.md`
- [x] T007 Live: Windows (no console window flashes), macOS; a newer release shows the line

  Done 2026-12-25. macOS (Mac mini, a build labelled 0.7.9): the first `info` started the check and
  printed nothing, `update.json` got `latest` 0.8.0, the next `info` printed `viberdb: version 0.8.0 is out
  (this is 0.7.9); update: viberdb upgrade`, `info` showed `newer: true`; `VIBERDB_NO_UPDATE_CHECK=1` hid the
  line; `docs` neither checks nor prints. Windows VM (the master build, started as a GUI program does,
  with a due check): no viberdb window in 6 s of polls every 50 ms and on screenshots, the background check
  wrote `latest` 0.8.0.