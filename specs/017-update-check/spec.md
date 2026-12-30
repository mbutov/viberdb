# Feature Specification: Check for a new release

**Feature Branch**: `017-update-check`

**Created**: 2026-12-24

**Status**: Implemented (2026-12-24)

**Input**: User description (issue #151): "Is there a check for a new version? If not, it must run periodically (a setting in the config) in the background; when a new version exists, write a mark into a file and on the next run print a suggestion to upgrade."

## Clarifications

### Session 2026-12-24 (the owner)

- Q: Is the check on by default? -> A: Yes. The promise about the network is reworded: viberdb goes to the network only to check for a new version of itself and to download it. The constitution (principle II) and the privacy section of the docs say so (a separate PR changes the constitution).
- Q: Where is the config, in which format? -> A: In the viberdb directory of the user's profile; the format is proposed by the agent: TOML, `config.toml`, see FR-004 and Key Entities.
- Q: Is the suggestion shown to agents? -> A: Yes: on stderr of every command whatever stderr is, in `info` (also through MCP); the agent documentation tells agents to pass it on to the owner once and not to upgrade without consent.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Know that a new version is out (Priority: P1)

The owner runs viberdb from time to time and learns that a newer release exists without visiting GitHub.

**Why this priority**: this is the goal: an installed binary otherwise stays old, with the bugs fixed long ago.

**Independent Test**: with a fake release source newer than the binary, run any command twice: the first run starts the check, the second prints one line on stderr suggesting `viberdb upgrade`.

**Acceptance Scenarios**:

1. **Given** a fresh installation without a config and the period passed, **When** the owner runs a command, **Then** the command runs as usual and the check runs in the background without delaying it.
2. **Given** the previous check found a newer release, **When** the owner runs a command, **Then** stderr has one line naming both versions and the command `viberdb upgrade`; stdout is unchanged.
3. **Given** the owner upgraded, **When** a command runs, **Then** the suggestion is gone.
4. **Given** no network, **When** the check runs, **Then** nothing is printed and the command is not affected.

---

### User Story 2 - Turn it off or change the period (Priority: P2)

The owner (or an agent's environment, CI) sets the period or turns the check off.

**Independent Test**: set the period to 0 (off) in the config, or the environment variable; no network request is made (checked with a fake source that records requests).

**Acceptance Scenarios**:

1. **Given** the config sets `check_days = 0` in `[update]`, **When** commands run, **Then** no request is made.
2. **Given** `VIBERDB_NO_UPDATE_CHECK=1`, **When** commands run, **Then** no request is made, whatever the config says.

### Edge Cases

- The suggestion never goes to stdout: JSON Lines, TSV and the output of `sql` stay clean.
- The MCP server does not add it to every response: `info` has it as a field (`update`), agents see it there.
- `upgrade`, `install`, `uninstall`, `docs` and `--version` do not start a check.
- Two runs at once start at most one check (a lock file); a check that hangs ends by a timeout.
- Tests and CI make no requests (the environment variable is set in them).
- A release of another kind (prerelease, draft) does not count.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST check for a newer release at most once per period (7 days unless the config says otherwise; on without a config), in the background, without delaying or changing the command that started it.
- **FR-002**: The check MUST ask only what `upgrade` asks (the redirect of `releases/latest`), without data about the user, the profile or the history.
- **FR-003**: A found newer release MUST be written into a mark file in the cache directory; the next runs MUST print one line on stderr with the current and the new version and `viberdb upgrade`, until the binary is that version or newer; `info` MUST show the newer version as a field in text and JSON.
- **FR-004**: The period MUST be set in the config file (`check_days` of `[update]`); 0 turns the check off; `VIBERDB_NO_UPDATE_CHECK=1` turns it off whatever the config says. A missing config means the defaults; a config viberdb cannot read is reported once on stderr and its settings are not used, except that `backup`, `export` and `forget --excluded`, which write by the config, MUST stop with code 1 (#333); keys it does not know are ignored (a config of a newer version works with an older one).
- **FR-005**: Failures of the check (no network, a timeout, a wrong answer) MUST be silent and MUST NOT change the exit code of any command.
- **FR-006**: The documentation (en, ru), `llms.txt`, `llms.ru.txt` MUST describe the check, its period, how to turn it off and what it sends; the privacy section MUST say that viberdb goes to the network only to check for a new version and to download it.
- **FR-007**: The agent documentation MUST tell agents: when stderr or `info` names a newer version, say so to the owner once and suggest `viberdb upgrade`; do not upgrade without the owner's consent.
- **FR-008**: `info` MUST show the path of the config and whether the check is on.

### Key Entities

- **Config**: `config.toml` in the viberdb directory of the user's profile: `$XDG_CONFIG_HOME/viberdb/` or `~/.config/viberdb/` (Linux), `~/Library/Application Support/viberdb/` (macOS), `%APPDATA%\viberdb\` (Windows); `VIBERDB_CONFIG` names another file. TOML, one table per area, so later settings (the cache, the backup) get their own tables:

  ```toml
  # viberdb settings; a missing key means its default
  [update]
  # days between the background checks for a new release; 0 turns the check off
  check_days = 7
  ```

  viberdb does not create the file; the docs show it.
- **Mark**: `update.json` in the cache directory: the time of the last check and the newest version it saw (`{"checked": "2026-12-24T10:00:00Z", "latest": "0.8.0"}`); `uninstall` removes it with the cache.

## Success Criteria *(mandatory)*

- **SC-001**: A command with the check due finishes as fast as without it (within 10 ms).
- **SC-002**: With the check off no request leaves the machine (a fake source records none).
- **SC-003**: After a newer release appears, the suggestion shows on the first run after the next check.

## Assumptions

- The release source and the version comparison are those of `upgrade` (`setup::net`, `pick_tag`).
- The background check is a detached child process of the same binary (`viberdb __check-update`), so a short command does not wait for it.
