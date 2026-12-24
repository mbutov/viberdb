# Feature Specification: Continuous backup

**Feature Branch**: `018-continuous-backup`

**Created**: 2026-12-24

**Status**: Draft

**Input**: User description (issue #174): "On the forum a user wants the backup saved all the time, live. `watch` does that as a side effect, but there is no such function. Plus the user has to deal with the configuration, the registration of a service and so on."

## Clarifications

### Open questions for the owner

- Q1: The resident process. The constitution says "a new dependency, process or cache appears only if a requirement cannot be met without it". A message that lives in Viber shorter than the period of cron does not get into the copy (the deletion journal of the cache keeps no text, research of this spec), so the requirement "every message that lived a minute is in the copy" needs a process that follows Viber. Is this reason enough, or is a line in the constitution needed?
- Q2: The name of the command that registers the service: `viberdb install --service backup DIR`, `viberdb backup DIR --install`, or a separate `viberdb service install`.
- Q3: Does the service start at logon (only while the user is logged in, as Viber itself) or at boot (Linux `loginctl enable-linger`)? The proposal: at logon; Viber Desktop runs only in a session anyway.

## Research

- A sync of the cache (spec 001) is cheap: it reads the live files and rewrites the changed pages. A rebuild of the backup copy (spec 002) is dearer: a page copy of the cache and the merge with the previous history.
- The deletion journal of the cache (spec 013) records when a message was deleted, its chat, token and event id, but no text: a message that came and went between two runs of `backup` is not in the copy, whatever the journal says.
- `watch` (spec 005) already follows the live files by polling (`--interval`) and syncs the cache; it does not touch a backup copy.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - The copy follows Viber (Priority: P1)

The owner runs `viberdb backup DIR --follow`; while Viber works, the copy in DIR keeps every message, also those deleted soon after they came.

**Why this priority**: this is the goal: a message deleted within an hour is lost with a backup from cron.

**Independent Test**: a fake live profile; with `--follow` running, a message is written into the WAL and deleted 70 seconds later; the copy has it, marked "deleted in Viber".

**Acceptance Scenarios**:

1. **Given** `backup DIR --follow` runs, **When** Viber writes a message, **Then** the copy has it within the delay of FR-002.
2. **Given** a message stayed in Viber at least the delay of FR-002 and then was deleted, **When** the copy is updated, **Then** it keeps the message with the mark "deleted in Viber".
3. **Given** Viber does not write, **When** `--follow` runs, **Then** nothing is written into DIR and the process uses almost no CPU.
4. **Given** the process is stopped (Ctrl+C, SIGTERM, the end of the session), **When** it stops, **Then** the copy is complete and consistent (the last changes are written, no half-written history).

---

### User Story 2 - A service viberdb registers itself (Priority: P2)

The owner runs one command; the continuous backup starts with every session, without editing cron, systemd units, LaunchAgents or the Task Scheduler by hand.

**Independent Test**: on each platform in CI the command writes the service file (a systemd user unit, a LaunchAgent plist, a scheduled task definition) with the right command line, `--dry-run` prints it, `uninstall` removes it; the registration itself is checked live.

**Acceptance Scenarios**:

1. **Given** no service, **When** the owner registers it with DIR, **Then** viberdb writes the service definition for the platform, starts it, and prints what it wrote and how to stop it.
2. **Given** a registered service, **When** the owner runs `viberdb uninstall` or the command to remove the service, **Then** the service is stopped and its definition removed.
3. **Given** a registered service, **When** `viberdb info` runs, **Then** it shows the service, its directory and whether it runs.

### Edge Cases

- Two processes on one copy (`--follow` and `backup` from cron, two services): the second waits for the lock of the copy or reports it is busy; the copy is never written by two at once.
- `watch` and `--follow` at once: they share the cache under its lock (spec 001), neither breaks the other.
- Viber is not running or the profile is absent: the process waits and checks again, it does not exit.
- The copy directory is on a removable or network disk that goes away: the process reports it once on stderr (the log of the service) and tries again later.
- A long burst of writes (Viber loads history after a long time offline): the copy is updated at most once per the minimum interval, not after every page.
- The laptop sleeps: after the wake-up the process continues without a rebuild from scratch.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `backup DIR --follow` MUST run until stopped, sync the cache whenever the live files change (as `watch` does), and update the copy in DIR with the same rules as `backup DIR` (spec 002).
- **FR-002**: The copy MUST be updated at most once per a minimum interval (default 60 s) and at least within that interval after the live files changed; a message that stayed in Viber at least that long MUST be in the copy.
- **FR-003**: When stopped by a signal or the end of the session, the process MUST finish the update in progress or leave the copy as it was before it; it MUST NOT leave a half-written history (spec 002 FR-009).
- **FR-004**: Only one writer per copy: the process MUST hold the lock of the copy while it updates it, and `backup DIR` from elsewhere MUST wait for it or report it busy.
- **FR-005**: viberdb MUST register the continuous backup as a user service without admin rights: a systemd user unit (Linux), a LaunchAgent (macOS), a task at logon (Windows); and remove it on request and in `uninstall`.
- **FR-006**: The directory, the minimum interval and whether the service runs MUST be settings in `config.toml` (spec 017), table `[backup]`; the service runs `viberdb backup --follow` with them.
- **FR-007**: The process MUST write its messages (updates, errors) where the platform keeps the logs of user services (the journal, `~/Library/Logs`, a file next to the cache on Windows) and nothing else; it MUST NOT print message texts.
- **FR-008**: The documentation (en, ru), `llms.txt`, `llms.ru.txt` MUST describe `--follow`, the service, its settings, how to stop and remove it.

### Key Entities

- **Follower**: the process of `backup --follow`: the copy it writes, the minimum interval, the time of the last update.
- **Service**: the platform definition that starts the follower with the session.

## Success Criteria *(mandatory)*

- **SC-001**: A message that stayed in Viber 60 seconds is in the copy (test with a fake profile).
- **SC-002**: Without writes of Viber the follower uses under 1% of one CPU and writes nothing.
- **SC-003**: The owner sets up the continuous backup with one command and removes it with one command, on each platform.

## Assumptions

- The follower polls the live files as `watch` does (spec 005), no file system notifications: the same code on all platforms.
- The update of the copy is `backup DIR` as it is now, run more often; a cheaper incremental update of the copy is a later step if the measurement shows a need.
