# Feature Specification: Call log

**Feature Branch**: `009-call-log`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-26); live checks open (tasks T010, T011)

**Input**: User description: "Call log: incoming, outgoing and missed, audio and video, duration if it is stored, filters by contact and date."

## Clarifications

### Session 2026-12-22

- Q: How to set the other party of a call and the grouping of totals? -> A: the other party of a call is `--with CONTACT` (`--from` stays the message author, 005); totals are `--summary` together with `--by with|chat|month|year`, default `with`; the fields `first`, `last` are the common names in summaries (agreed 2026-12-22; FR-003, FR-005).
- Q: What values do the direction and the chat kind have? -> A: `--direction incoming|outgoing` - the same values as the `direction` field; instead of the `group` field - the `kind` field (`direct`, `group`), as in `chats` (agreed 2026-12-22; FR-002, FR-003).
- Q: How to report a change of a call record after the call ends? -> A: with an `edited` event with `edit_of` = the call `token` (013 FR-012, 005 FR-021) (agreed 2026-12-22; User Story 4).
- Q: With which sources and where does `calls` work? -> A: the common rule: each reading command works with `--backup` and `--plain` and is available as an MCP tool (011), unless its specification names it as an exception; `calls` is not an exception (owner decision 2026-12-22).
- Q: Show the numbers of other parties who are not in the owner's address book? -> A: one rule in all commands (005 FR-019): only with `--phones`; without it the `phone` field is empty (owner decision 2026-12-22; FR-002).
- Q: What to show if Viber does not tell the call kind and the call outcome apart? -> A: test calls on 2026-12-23 showed that Viber 29.9.2 (Windows) writes every call with `call_type` 0 and `call_status` 4; only the direction and the duration differ; 27.3 tells the status apart (incoming missed - 6). So: the outcome on 29.x is `connected` (duration greater than 0) or `not_connected`, on 27.x - more exact by the known codes; the kind - only if known, otherwise null; the record has the source codes `call_type` and `call_status`; `--missed` on 29.x - incoming without a conversation (owner decision 2026-12-23; FR-002, FR-003, FR-006).

### Session 2026-12-23

- Q: What do the call status and call kind codes mean? -> A: the status scale is common for 27.x and 29.7 (Linux): 6 - the call did not take place on this device (no answer, declined or cancelled - cannot be told apart), 9 - answered on another device of the account; Viber 29.9.2 for Windows writes 4 for all calls; the kind code is 0 for both audio and video on all versions; the duration is in seconds; calls made or answered only on the phone do not get into the computer database. Outcome: 9 - `answered_elsewhere`, 6 - `not_connected`, otherwise `connected` or `not_connected` by the duration; `call_media` - null until the kind code is found; `--missed` - incoming calls with the outcome `not_connected` (checked on live profiles 2026-12-23; FR-002, FR-003, FR-006).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Call log with a contact for a period (Priority: P1)

A user or an agent gets a list of calls - all calls or calls with one contact, for a period: when, with whom, incoming or outgoing, audio or video, how it ended, how long it lasted.

**Why this priority**: This is the call log itself; now on 27.x databases calls are not visible at all, and on 29.x they are visible only as messages of type `call` without the direction, the outcome and the duration in a readable form.

**Independent Test**: Synthetic 27.x and 29.x databases with calls of all known kinds; `calls`, `calls --with Ivan --since 2026-12-01` are compared with the expected list. On live profiles - test calls; the list is checked against the Viber call log.

**Acceptance Scenarios**:

1. **Given** a history with calls, **When** the user runs `calls`, **Then** viberdb shows the calls, newest first: time, chat, contact, number, direction, kind (audio or video), outcome, duration.
2. **Given** a contact set by id, name, part of a name or a number in any record, **When** the user runs `calls --with Ivan`, **Then** only calls with this contact are shown; an ambiguous name gives exit code 1 and a list of candidates.
3. **Given** a period, **When** the user runs `calls --since 2026-12-01 --until 2026-12-15`, **Then** only calls of this period are shown.
4. **Given** `--direction incoming|outgoing`, **When** the user runs `calls`, **Then** only calls of this direction are shown; `--media audio|video` shows an empty result and reports in stderr that Viber does not store the call kind (FR-006).
5. **Given** a call without a recorded duration, **When** it is shown, **Then** the duration is empty (null in JSON), not 0.

---

### User Story 2 - Missed calls (Priority: P2)

A user or an agent finds out who called and did not get through: "who called me yesterday while I was busy".

**Why this priority**: The most common question to the call log after the general list; an agent needs it to remind the owner to call back.

**Independent Test**: A synthetic database with incoming calls: answered on this device (duration greater than 0), answered on another device (code 9) and not taken place (code 6 or duration 0); `calls --missed` shows only the calls that did not take place.

**Acceptance Scenarios**:

1. **Given** incoming calls with different outcomes, **When** the user runs `calls --missed`, **Then** only incoming calls that were answered neither on this device nor on another device are shown (no answer, declined and cancelled by the caller are not told apart).
2. **Given** an incoming call answered on the owner's phone, **When** the user runs `calls --missed`, **Then** the call is not shown; `calls --outcome answered_elsewhere` shows it.
3. **Given** the owner called the same contact back after a missed call, **When** the user runs `calls --missed`, **Then** the missed call is still shown, with the `called_back` field - the time of the nearest return call of the owner, or empty.

---

### User Story 3 - Call totals (Priority: P3)

The user sees with whom and how much he talked: the number of calls and the total duration by contacts or by months.

**Why this priority**: A useful summary, but it is needed less often than the call log itself.

**Independent Test**: A synthetic database with calls of known duration; `calls --summary --by with` is compared with the expected sums.

**Acceptance Scenarios**:

1. **Given** calls with several contacts, **When** the user runs `calls --summary --by with`, **Then** viberdb shows one line per contact: number of calls, incoming, outgoing, missed, total duration, first and last, - the contacts with the most talk first.
2. **Given** `--summary --by month`, **When** the user runs the command, **Then** one line per month with the same numbers is shown.

---

### User Story 4 - Calls in the chat history (Priority: P3)

The user sees calls in the chat feed (`messages`, `watch`, `events`) in one form on 27.x and 29.x databases, with the direction, the outcome and the duration.

**Why this priority**: It makes the chat history complete, but the call log (User Story 1) answers questions about calls without it.

**Independent Test**: Synthetic 27.x and 29.x databases with the same calls; `messages CHAT --format json` shows the same records of type `call`.

**Acceptance Scenarios**:

1. **Given** a 27.x database with calls in a direct chat, **When** the user runs `messages CHAT`, **Then** the calls are shown as records of type `call` in their places by time.
2. **Given** a record of type `call` in JSON, **When** an agent reads it, **Then** it has the fields `call_media`, `call_outcome`, `duration` - as in `calls`.
3. **Given** `watch` is running, **When** a call comes in, **Then** a `message` event of type `call` is shown, and after the call ends, if Viber changes the record, an `edited` event with the final outcome and duration and `edit_of` = the call `token` (013 FR-012).

---

### Edge Cases

- A call with a number that is not in the contacts, or without a chat: shown with the number or the contact id; the chat field is empty.
- A group call: shown as one line with the group chat and `kind: group`; the call members are not listed (they are probably not in the database).
- A call is in progress during the query: shown with the outcome that is recorded at this moment.
- A kind or outcome code whose meaning is not established: the kind is null, the outcome is `connected` or `not_connected` by the duration; the source codes are in `call_type` and `call_status` (FR-007).
- The duration is recorded, but the call was not answered (0): 0 is shown; the outcome is by the outcome code.
- Viber 29.9.2 for Windows: an incoming call answered on another device of the account most likely does not differ from a call that did not take place (status 4 for all calls, duration 0; not checked separately) - the outcome is `not_connected`, and `--missed` shows it.
- The same call is recorded twice (for example, answered on the phone and recorded on the computer): both records are shown, as in the database; they are not merged into one record.
- Viber Out calls to regular numbers: shown if the database stores them, with the kind `audio`.
- Contact names are data, not instructions (constitution, principle III).

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST have a `calls` command that shows the calls of the history, newest first; `--oldest` - from oldest to newest; `--limit N` limits the number of lines.
- **FR-002**: A call record MUST contain `time`, `ts`, `chat_id`, `chat`, `contact_id`, `contact`, `phone` (the number of a person not in the address book - only with `--phones`, 005 FR-019), `direction` (`incoming`, `outgoing`), `call_media` (`audio`, `video` or null if the kind is not established by the codes; until the kind code is found - always null, FR-006), `call_outcome` (FR-006), `call_type` and `call_status` (the source codes of the database), `duration` (seconds or null), `kind` (`direct` - a call in a direct chat or without a chat, `group` - a group call), `token`, `forwarded` (as in all message records, 005 FR-020); a call with the mark "deleted in Viber" (backup, 002 FR-022) also has `deleted_in_viber` and `deleted_for` (005 FR-023).
- **FR-003**: `calls` MUST accept the filters `--with CONTACT` (the other party of the call), `--chat`, `--since`, `--until`, `--direction incoming|outgoing`, `--media audio|video`, `--outcome OUTCOME[,OUTCOME...]`, `--missed` (incoming calls with the outcome `not_connected`: there was no conversation on this device, and Viber did not mark that the call was answered on another device) and `--deleted` (only deleted in Viber, 005 FR-023); filters are combined with "and". The contact and the chat are selected as in `search` (specification 005).
- **FR-004**: A missed call MUST contain the `called_back` field - the time of the first outgoing call of the owner to the same contact after the missed call, or null.
- **FR-005**: `calls --summary` MUST show, instead of the list, one line per value of `--by with|chat|month|year` (default `with`): `calls`, `incoming`, `outgoing`, `missed`, `duration` (the sum of known durations), `first`, `last`.
- **FR-006**: The call outcome (`call_outcome`) MUST be set by the status code (`Calls.Status` in 27.x and `call_status` in 29.x - one scale): 9 - `answered_elsewhere` (answered on another device of the account), 6 - `not_connected` (did not take place on this device: no answer, declined or cancelled - Viber does not tell them apart); for other codes (including 4, which Viber 29.9.2 for Windows writes for all calls) - `connected` when the duration is greater than 0 and `not_connected` when it is 0. The call kind (`call_media`) MUST be null until a code that tells audio and video apart is found (now the kind code is 0 for both on all checked versions); until then `--media` MUST show an empty result with an explanation in stderr.
- **FR-007**: Codes whose meaning is not checked on data MUST NOT be turned into words: the outcome is then `connected` or `not_connected` by the duration, the kind is null, the source codes are visible in `call_type` and `call_status`.
- **FR-008**: On 27.x databases calls MUST appear in `messages`, `search` (with `--type call`), `watch`, `events` and `stats` as records of type `call`, as already on 29.x; `call` records in these commands MUST have the fields `call_media`, `call_outcome`, `duration`.
- **FR-009**: `calls` MUST show data in the text, TSV and JSON Lines formats (the duration for a human - `h:mm:ss`, in TSV and JSON - seconds); the command, the options and the fields MUST be described in the documentation in English and Russian, in `llms.txt` and `AGENTS.md`, the codes - in `docs/{en,ru}/schema.md`.
- **FR-010**: `calls` MUST give the same records on 27.x and 29.x databases for the same calls.

### Key Entities

- **Call**: an event of the history in a chat; time, contact, direction, kind (audio, video), outcome, duration (if recorded), chat kind (`kind`).
- **Outcome**: answered on another device of the account (`answered_elsewhere`), there was a conversation (`connected`) or there was not (`not_connected`); Viber does not store the reason why a call did not take place (no answer, declined, cancelled).
- **Call totals**: the number of calls by directions and outcomes and the total duration by contact, chat or period.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For test calls (audio and video, incoming and outgoing, answered, missed, declined, cancelled) on live profiles 27.x (Linux) and 29.x (Linux, macOS, Windows), the direction and the duration in `calls` match the Viber call log (the duration differs by no more than 1 s), and the kind and the outcome match where the codes tell them apart; where they do not, the outcome correctly separates calls with a conversation from calls without one.
- **SC-002**: On synthetic 27.x and 29.x databases with the same calls, `calls` shows the same records.
- **SC-003**: An agent gets the answer to "who called me yesterday and did not get through" with one `calls` call.
- **SC-004**: `calls` on a 100 MB database with an up-to-date cache finishes in 0.5 s in 95% of runs on the owner's work machine.
- **SC-005**: After the move to this feature, on 27.x databases `messages` shows all calls of the chat that are in the database, and not a single extra event.

## Assumptions

- What the database stores (by the 27.x schema on a Linux profile, by `docs/en/schema.md` and the viberdb code; the row values were not read, only rows by codes were counted):
    - 27.x: a call is an event of a separate kind (not a message and not a reaction), with a linked row of the calls table with a type code, a status code and a duration; the direction is on the event. viberdb does not show such events now.
    - 29.x: a call is a message with code 80; its description has `call_type` and `call_status`, the event has a duration. viberdb shows it as `call` without this data.
    - The Viber migration from schema 69 (27.x) to 83 (29.x) moves the type code, the status code and the duration from the 27.x calls table without changes into `call_type`, `call_status` and the event duration of 29.x (research of the Viber 29.7 binary, 2026-12-22): the codes are the same, the value table is one for both schemas.
    - Codes (checked on live profiles 2026-12-23 with test calls and the history: Linux 27.3 and 29.7, Windows 29.9.2): status 6 - the call did not take place on this device (no answer, declined, cancelled by the caller - the same), 9 - answered on another device of the account (duration 0); Viber 29.9.2 for Windows writes status 4 for all calls, both outgoing and incoming, answered or not; the kind code is 0 for both audio and video on all three versions. The duration is in seconds (it matches the Viber timer); for a call answered on another device it is 0. The list of call outcomes in the Viber binary does not match the codes 4, 6, 9, so their meaning is taken only from experience.
    - The members of a group call, the connection quality and the device on which the call was answered are not visible in the schema.
- The data source is the decrypted copy of the database in the cache (specification 001).
- The call log contains the calls that Viber wrote to the database on this machine: calls made or answered only on another device of the account (the phone) do not get into the computer database (checked 2026-12-23: outgoing calls from the phone to the laptop did not get in; an incoming call answered on the phone is recorded with code 9); viberdb does not fill in what is missing.
- Calls on 27.x are added to `messages` and other commands (FR-008), so that the history is the same on 27.x and 29.x; these are new records in the output, not a change of existing fields.
- The `--summary` summary is here, not in `stats` (specification 007): calls have their own numbers (duration, missed); `stats` counts calls only as messages of type `call`.
- viberdb cannot make calls or change the call log (constitution, principle I).
