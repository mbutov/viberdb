# Feature Specification: A history of a copy back into Viber

**Feature Branch**: `023-restore-into-viber`

**Created**: 2026-12-29

**Status**: Approved and implemented (2026-12-29); the live checks SC-002 and SC-003 are open

**Input**: The owner had old histories merged into their live Viber by hand (scripts, 2026-12-29) and asked for the return of a copy's history into Viber as an idea to specify.

## Clarifications

### Session 2026-12-29 (the owner approved the proposed answers)

- Q: The messages the owner deleted in Viber: leave them out unless `--with-deleted` is given? -> A: Yes. A message deleted for everyone comes back in no case: Viber has its row.
- Q: The two one-to-one chats of one person (one known by the phone, one by the Viber id): join them by themselves when the match is certain, or only with `--join-chats`? -> A: Only report the pairs, join with `--join-chats`: a wrong join cannot be taken apart in Viber.
- Q: Posts of communities and channels Viber already has: leave them out? -> A: Yes, as in the merge by hand; Viber loads them from its server by itself.
- Q: Should viberdb also put the file into the profile? -> A: No. The constitution (I) forbids writing into a profile; the command prints the steps.

## Research

- The merge by hand: the profile's own database was the base, the rows it lacked came from the old one, 480 contacts and 10 messages were added; every row of the profile stayed as it was, Viber opened the result.
- Viber takes a plain `viber.db` in place of its own and encrypts it at the first start (checked with 29.9.2 and 29.11, see "Moving the history into another Viber" in the documentation).
- A history of a copy does not fit as it is: no triggers of Viber, tables of viberdb, ids below zero.
- One person may be two contacts without a common key; that gave 10 split chats.
- Viber gives ids with AUTOINCREMENT (`sqlite_sequence`); it sorts a chat by `SortOrder`, `TimeStamp` (its index), and `SortOrder` equals `Token` in all of 182 930 events of a real history of schema 69: a message brought back with its own values is in its place.
- An older Viber does not open the schema of a newer one.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - What Viber lost comes back (Priority: P1)

After a reinstallation Viber has only a part of the history; the backup copy has all of it. The owner runs `viberdb --backup DIR restore --profile PROFILE -o viber.db`, quits Viber, puts the file in place as the printed steps say, and sees the whole history in Viber.

**Independent Test**: a synthetic profile with a part of the messages and a copy with all; the file has the messages of both, and every row of the profile is in it unchanged.

**Acceptance Scenarios**:

1. **Given** a copy with messages the profile lacks, **When** `restore` runs, **Then** the file has them in their chats, with authors, reactions, calls and metadata, in the order of time.
2. **Given** a message both have, **When** `restore` runs, **Then** the row of the profile stays as it is.
3. **Given** a chat or a contact only the copy has, **When** `restore` runs, **Then** it is in the file with its members.
4. **Given** any run, **When** it ends, **Then** the profile and the copy are byte for byte what they were.
5. **Given** a file made by `restore`, **When** `restore` runs again with it as the base, **Then** nothing is added.

---

### User Story 2 - See it before doing it (Priority: P1)

`restore --dry-run` prints what would be added and what is left out, with the reason, and writes nothing.

**Acceptance Scenarios**:

1. **Given** `--dry-run`, **When** `restore` runs, **Then** it reports the counts of messages, chats, contacts and reactions to add, of deleted messages and community posts left out, and the pairs of split chats, and no file appears.
2. **Given** the same command without `--dry-run`, **When** it ends, **Then** its counts are the same.

---

### User Story 3 - One person, one chat (Priority: P2)

With `--join-chats` the two one-to-one chats of the same person become one.

**Acceptance Scenarios**:

1. **Given** one contact with only a phone and one with only a Viber id, and proof in the copy that they are one person, **When** `restore --join-chats` runs, **Then** one contact and one chat stay, with the messages of both and the later of the two read marks.
2. **Given** a pair that only looks alike (the same name), **When** `restore --join-chats` runs, **Then** it is not joined, only reported.

---

### User Story 4 - Only some chats (Priority: P3)

`--chat CHAT` (repeatable), `--since` and `--until` limit what is added, by the rules of the other commands.

### Edge Cases

- The schema of the copy is newer than that of the profile: an error that asks to update Viber first. An older one is taken up as in `backup`.
- Viber runs, or writes after the file was made: messages that came later would be missing from the file. The steps say to quit Viber first; `restore` warns when Viber wrote into its journal within the last two minutes (the journal stays after Viber quits, so its presence says nothing).
- The profile is of another account than the copy: an error.
- `-o` names an existing file or a path inside a Viber profile: an error.
- A copy of several accounts: the account of the profile is taken.
- Received files are not in the database: the report says how many of the added messages have files that are not on this machine; the copy's `files/` stays where it is.
- Not enough disk space or a cancelled run: no unfinished file stays under the name of `-o`.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: `restore` MUST take the copy from `--backup DIR` and the profile from `--profile` (or the default one), and write a plain database to `-o FILE`, accessible only to the owner. It MUST NOT write into the profile or the copy.
- **FR-002**: The base of the file MUST be the database of the profile with its schema, triggers, settings, read marks and pending uploads; no row of it is changed or removed, except the counters of ids, the read mark of a chat that got messages (FR-007), and by `--join-chats` the joined contacts and chats.
- **FR-003**: Contacts and chats MUST be matched by the rules of the merge of sources (spec 004), messages by token.
- **FR-004**: Added rows MUST get new positive ids above the counters of the profile, and the order values that put them in their place by time.
- **FR-005**: The file MUST have no tables or marks of viberdb.
- **FR-006**: Messages the owner deleted MUST stay out, unless `--with-deleted` is given; posts of communities the profile has MUST stay out.
- **FR-007**: Added messages MUST NOT be shown as unread (where the profile has unread messages of its own in the chat, its read mark stays and the command prints how many added ones are after it), and MUST NOT be put into a queue of sending.
- **FR-008**: Before the file gets its name, `restore` MUST check it: integrity, foreign keys not worse than in the profile, every row of the profile present, no message twice. When a check fails, no file is given.
- **FR-009**: The command MUST print the counts of User Story 2 (also as JSON and TSV) and the steps to put the file in place, the safe copy of the profile first and the way back.
- **FR-010**: It MUST NOT be a tool of the MCP server; the agent documentation MUST say that an agent runs it only when the owner asks, and does not replace the file in the profile unless told to.
- **FR-011**: The documentation (en, ru) MUST describe it in place of the present "There is no command yet".

### Key Entities

- **Base**: the database of the profile, which wins wherever both have something.
- **Addition**: what only the copy has and the rules let in.
- **Split pair**: two contacts of one person with a one-to-one chat each.

## Success Criteria *(mandatory)*

- **SC-001**: On synthetic data of the schemas 69 and 83-86, every message of the profile and every allowed message of the copy is in the file exactly once.
- **SC-002**: Viber of each schema family that can be run (69 and the newest) starts with such a file on a test account, shows the added messages in the order of time, sends and receives, and sends nothing old again.
- **SC-003**: After `--join-chats`, a new message of the joined person lands in the one chat (live, a test account).
- **SC-004**: The merge of 2026-12-29 repeated by the command gives the same counts as the scripts, or each difference is explained.

## Assumptions

- The owner replaces the file themselves and keeps the old one until the history looks right.
- The history returns only to this installation: Viber does not send it to the phone or to other computers.
- Moving to another account is out of scope.
