# Feature Specification: Check for a new release

**Feature Branch**: `017-update-check`

**Created**: 2026-12-24

**Status**: Draft

**Input**: User description (issue #151): "Is there a check for a new version? If not, it must run periodically (a setting in the config) in the background; when a new version exists, write a mark into a file and on the next run print a suggestion to upgrade."

## Clarifications

### Open questions for the owner

- Q1: Is the check on by default? Options: on (every 7 days), off until the config turns it on. The constitution says viberdb uses the network only to install and update itself, and the docs ("Privacy") promise the network only in `upgrade`. A check on by default changes that promise; the docs and maybe the constitution need the owner's decision.
- Q2: The config file: where (`$XDG_CONFIG_HOME/viberdb/config.toml`, macOS `~/Library/Application Support/viberdb/`, Windows `%APPDATA%\viberdb\`), and which format (TOML, as Cargo and the site configs use).
- Q3: Is the suggestion printed for agents too (stderr of every command, `info`), or only when stderr is a terminal?

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Know that a new version is out (Priority: P1)

The owner runs viberdb from time to time and learns that a newer release exists without visiting GitHub.

**Why this priority**: this is the goal: an installed binary otherwise stays old, with the bugs fixed long ago.

**Independent Test**: with a fake release source newer than the binary, run any command twice: the first run starts the check, the second prints one line on stderr suggesting `viberdb upgrade`.

**Acceptance Scenarios**:

1. **Given** the check is on and its period passed, **When** the owner runs a command, **Then** the command runs as usual and the check runs in the background without delaying it.
2. **Given** the previous check found a newer release, **When** the owner runs a command, **Then** stderr has one line naming both versions and the command `viberdb upgrade`; stdout is unchanged.
3. **Given** the owner upgraded, **When** a command runs, **Then** the suggestion is gone.
4. **Given** no network, **When** the check runs, **Then** nothing is printed and the command is not affected.

---

### User Story 2 - Turn it off or change the period (Priority: P2)

The owner (or an agent's environment, CI) sets the period or turns the check off.

**Independent Test**: set the period to 0 (off) in the config, or the environment variable; no network request is made (checked with a fake source that records requests).

**Acceptance Scenarios**:

1. **Given** the config sets `update_check_days = 0`, **When** commands run, **Then** no request is made.
2. **Given** `VIBERDB_NO_UPDATE_CHECK=1`, **When** commands run, **Then** no request is made, whatever the config says.

### Edge Cases

- The suggestion never goes to stdout: JSON Lines, TSV and the output of `sql` stay clean.
- The MCP server does not print it into responses; at most a note in `info`.
- `upgrade`, `install`, `uninstall`, `docs` and `--version` do not start a check.
- Two runs at once start at most one check (a lock file); a check that hangs ends by a timeout.
- Tests and CI make no requests (the environment variable is set in them).
- A release of another kind (prerelease, draft) does not count.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST check for a newer release at most once per period (days, from the config), in the background, without delaying or changing the command that started it.
- **FR-002**: The check MUST ask only what `upgrade` asks (the redirect of `releases/latest`), without data about the user, the profile or the history.
- **FR-003**: A found newer release MUST be written into a mark file in the data directory; the next runs MUST print one line on stderr with the current and the new version and `viberdb upgrade`, until the binary is that version or newer.
- **FR-004**: The period MUST be set in a config file; 0 turns the check off; `VIBERDB_NO_UPDATE_CHECK=1` turns it off whatever the config says.
- **FR-005**: Failures of the check (no network, a timeout, a wrong answer) MUST be silent and MUST NOT change the exit code of any command.
- **FR-006**: The documentation (en, ru), `llms.txt`, `llms.ru.txt` MUST describe the check, its period, how to turn it off and what it sends; the privacy section MUST stay true.

### Key Entities

- **Config**: the file of settings of viberdb; this feature adds the period of the check.
- **Mark**: the file with the time of the last check and the newest version it saw.

## Success Criteria *(mandatory)*

- **SC-001**: A command with the check due finishes as fast as without it (within 10 ms).
- **SC-002**: With the check off no request leaves the machine (a fake source records none).
- **SC-003**: After a newer release appears, the suggestion shows on the first run after the next check.

## Assumptions

- The release source and the version comparison are those of `upgrade` (`setup::net`, `pick_tag`).
- The background check is a detached child process of the same binary (`viberdb __check-update`), so a short command does not wait for it.
