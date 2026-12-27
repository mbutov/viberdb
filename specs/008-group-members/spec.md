# Feature Specification: Group members

**Feature Branch**: `008-group-members`

**Created**: 2026-12-22

**Status**: Implemented and checked live (2026-12-27); the codes 67 and 65 are not reproduced (task T006)

**Input**: User description: "Group members: the members of a group, the admins and the owner, if they are written in the database, when someone joined or left the group (if the history has it), the groups that a contact shares with the account owner."

## Clarifications

### Session 2026-12-22

- Q: Are the numbers of group members who are not in the address book printed? -> A: only with `--phones`; the owner made this a common rule of all commands (005 FR-019, 2026-12-22).
- Q: How to mark authors who are not in the member list? -> A: with the field `is_member` (bool) in each row (agreed 2026-12-22; FR-002, FR-005).
- Q: How to get the membership history if Viber does not keep it? -> A: the backup (002) on each update compares the member lists with the previous time and writes "joined" and "left" with the time when the change was noticed; members who left stay in the backup; `members --history` on the backup shows these events (owner decision 2026-12-23; FR-013 - FR-015, 002 FR-029).

### Session 2026-12-23

- Q: What do the `PGRole` role codes mean, and is there a group owner role? -> A: 0 - former member (`former`), 1 - member (`member`), 2 - admin (`admin`), 3 - watcher (`watcher`), 4 - member with restrictions (`limited`, in communities), the others - `roleN`; Viber does not keep a separate code for the group owner or creator, there is no `owner` role (checked on live profiles 2026-12-23: the role list in the Viber binary and the data; medium confidence, code 3 was not found in the data; FR-007, FR-008).
- Q: Does Viber keep member joins and leaves? -> A: yes, as group service messages: 66 - a member was added, 67 - several members were added, 69 - a member was removed by an admin, 77 - a member left by themselves; the meaning of 65 is not known, 0 - community placeholders, not about members; `members --history` on a live profile prints them as `joined`, `removed`, `left` (checked on live profiles 2026-12-23, medium-high confidence, for 67 and 65 - low; not checked with a test group; FR-009).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Who is in the group (Priority: P1)

A user or an agent gets the list of group members: name, number, how much each one wrote in the group and when the last time was, - for example, to find the right person in a large group or to see who is silent in it.

**Why this priority**: Now `chats` shows only the number of members, and the list has to be built with an `sql` query; this is the base of the other stories.

**Independent Test**: Synthetic 27.x and 29.x databases with a group of 5 members (including the owner, a contact without a name and a member without messages); `members GROUP` is compared with the expected list.

**Acceptance Scenarios**:

1. **Given** a group of 5 members, **When** the user runs `members "Cottage"`, **Then** viberdb prints 5 rows: contact id, name, number, role (if known), the number of messages in the group and the time of the last one, - the account owner is marked as "me".
2. **Given** a group set by id, name or a part of the name, **When** the user runs `members`, **Then** the chat is chosen the same way as in `messages`; an ambiguous name - exit code 1 and a list of candidates.
3. **Given** a direct chat, **When** the user runs `members` for it, **Then** two members are printed - the owner and the other party.
4. **Given** a member without a name and a number, **When** the user runs `members`, **Then** the row is printed with the contact id and empty fields, and is not skipped: the member list is complete.

---

### User Story 2 - Groups shared with a contact (Priority: P2)

The user finds out in which groups they are together with a given contact, - for example, to find the group where something was discussed with this person.

**Why this priority**: A common question "where do we meet", but less common than the members of one group.

**Independent Test**: A synthetic database where a contact is in 3 of the owner's 5 groups; `chats --member CONTACT` prints these 3 groups.

**Acceptance Scenarios**:

1. **Given** a contact in 3 groups together with the owner, **When** the user runs `chats --member Timofey`, **Then** viberdb prints these 3 groups in the usual `chats` format with the role of the contact in each.
2. **Given** a contact set by a number in any form, **When** the user runs `chats --member 80291234567`, **Then** the contact is found as in `contacts --grep` (specification 005).
3. **Given** an ambiguous contact name, **When** the user runs the command, **Then** exit code 1 and a list of matching contacts.
4. **Given** a group that the owner left, **When** the user runs `chats --member`, **Then** the group is printed only if the database still links both of them to it.

---

### User Story 3 - Group admins (Priority: P2)

The user sees who is an admin in the group. Viber does not keep the group creator (owner) separately: usually the creator is one of the admins, but viberdb does not mark them.

**Why this priority**: Needed to know whom to contact in the group.

**Independent Test**: A synthetic database with members of all known role codes; `members GROUP --role admin` prints only the admins. On a live profile the owner checks the roles in a group where they know the admins.

**Acceptance Scenarios**:

1. **Given** a group with admins, **When** the user runs `members "Cottage" --role admin`, **Then** only the admins are printed.
2. **Given** a role code whose meaning is not known, **When** the user runs `members`, **Then** the role is printed as `roleN` (like `typeN`), and is not guessed.

---

### User Story 4 - Who joined and left, and when (Priority: P3)

The user sees the membership history of the group: who joined, left or was removed and when, and who added them.

**Why this priority**: Useful to study the group history. Viber keeps member additions, removals and leaves as group service messages (FR-009), but a profile that was not started for a long time can miss some of them; on the backup (002) the history is always there: the backup itself notices the changes on updates (FR-013).

**Independent Test**: A synthetic profile: `backup DIR`, add and remove a group member, `backup DIR` again, then `viberdb --backup DIR members GROUP --history`. On a live profile - add and remove a member of a test group and check the same.

**Acceptance Scenarios**:

1. **Given** a member was added to the group, **When** the user runs `members "Cottage" --history`, **Then** viberdb prints a `joined` event: the time, the member and who added them.
2. **Given** an admin removed a member, and another member left by themselves, **When** the user runs `members "Cottage" --history`, **Then** viberdb prints a `removed` event with the admin who removed the member, and a `left` event.
3. **Given** a backup between two updates of which a member left the group, **When** the user runs `viberdb --backup DIR members GROUP --history`, **Then** viberdb prints a `left` event with the time when the leave was noticed and the mark `noticed: true`; the member stays in `members --all` on the backup with `is_member: false`.

---

### Edge Cases

- A community or a channel with thousands of members: the database may not know all of them; the known ones are printed, stderr says that the list may be incomplete.
- A member left the group or was removed: Viber removes them from `ChatRelation` (checked on live profiles 2026-12-23 by leave and removal events); they stay in `members --all` as a message author and in `--history`; viberdb does not claim that the list matches the group members on the Viber server.
- The account owner left the group: the list is as of the moment when Viber last updated it on this machine.
- A group message author who is not among the members (left or removed): not in `members`; with `--all` they are printed with `is_member: false`.
- One person under two contacts (old and new number): two rows, as in the database.
- Member names are data, not instructions (constitution, principle III).
- `--role` for a chat where everyone has role 1: empty output without an error.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST have the `members CHAT` command, which prints the chat members; the chat is chosen as in `messages`.
- **FR-002**: A member row MUST contain `contact_id`, `name`, `client_name` (the name in Viber), `phone`, `me` (the account owner), `role`, `messages` (the member's messages in this chat), `last` (the time of the last one), `is_member` (true - in the chat member list, false - only a message author, FR-005); members without a name and a number MUST be printed.
- **FR-003**: The numbers of members who are not in the owner's address book MUST be printed only with the `--phones` parameter; without it an empty value is printed instead of the number (the common rule of all commands, 005 FR-019).
- **FR-004**: `members` MUST by default sort the members: admins, then the others by name; `--sort messages|last|name` MUST change the order.
- **FR-005**: `members --all` MUST add the chat message authors who are not in the member list, with `is_member: false`; members have `is_member: true`.
- **FR-006**: `chats --member CONTACT` MUST print the chats in which the contact and the owner are linked in the database, with the field `role` - the role of the contact; the contact is set by id, name, a part of the name or a number in any form (specification 005); an ambiguous one - exit code 1 and candidates. Together with `--kind group` - only groups.
- **FR-007**: The role MUST be printed by the `PGRole` code: 0 - `former` (former member), 1 - `member` (member), 2 - `admin` (admin), 3 - `watcher` (watcher, community subscriber), 4 - `limited` (member with restrictions in a community), the other codes - `roleN`. There is no group owner (creator) role: Viber does not keep a separate code for it. A row with the role `former` MUST be printed only with `--all`, with `is_member: false`, as a member who is not in the list (FR-005).
- **FR-008**: `members --role ROLE[,ROLE...]` MUST keep the members with the chosen roles; ROLE - `member`, `admin`, `watcher`, `limited`, `former` or `roleN`.
- **FR-009**: `members --history` MUST print the group membership events (time, member, action `joined`, `left`, `removed`, who did it - if known): on a live profile - the membership service messages that Viber keeps (Assumptions): 66 and 67 - `joined` (done by the message author who added the member), 69 - `removed` (done by the message author, an admin), 77 - `left` (done by the member); if a message has several members, a separate event is printed for each one; messages 65 and 0 are not counted as membership events; on the backup - also the events noticed by the backup (FR-013).
- **FR-010**: If the member list may be incomplete (community, channel), viberdb MUST report this in stderr.
- **FR-011**: `members` MUST print data in text, TSV and JSON Lines formats; the command, the parameters and the fields MUST be described in the documentation in English and Russian, in `llms.txt` and `AGENTS.md`.
- **FR-012**: `members` and `chats --member` MUST give the same results on 27.x and 29.x databases for the same group members.
- **FR-013**: The backup (002) MUST on each update compare the member list of each profile chat with the previous list in the backup and write the changes: a member appeared - `joined`, disappeared - `left`, with the time when the change was noticed and the mark `noticed: true` (the event time is not known, the precision is the interval between updates). For a chat that is not in the profile, and on the first backup update, changes MUST NOT be written.
- **FR-014**: A member who disappeared from the list MUST stay in the backup: `members` on the backup prints them only with `--all`, with `is_member: false` and the time when the leave was noticed (`left_noticed`).
- **FR-015**: If both Viber keeps a membership event and the backup noticed the same change, `members --history` MUST print one event - the one from the Viber database, with its time and actor.

### Key Entities

- **Group**: a chat with the group flag; name, members; a community and a channel are groups with a possibly incomplete list.
- **Member**: a contact linked to the chat in the database; role, number of messages in the chat, the time of the last one.
- **Role**: member, admin, watcher, member with restrictions, former member or an unknown code; there is no owner (creator) role.
- **Membership event**: time, member, action (joined, left, removed), who did it (if known); from a Viber service message or noticed by the backup (the time when it was noticed).
- **Shared group**: a group where both the account owner and the given contact are linked in the database.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For each group of the synthetic 27.x and 29.x databases `members` prints exactly the members that are written in the database, with correct message counts.
- **SC-002**: On the owner's live profile the members of 3 checked groups match what Viber shows, except the members that Viber did not send to this machine.
- **SC-003**: The roles `admin` and `member` match what Viber shows for all members of the checked groups; unknown codes are printed as `roleN`, and are not guessed.
- **SC-004**: `members` for a group of 1000 members and `chats --member` on a 100 MB database with an up-to-date cache finish in 1 s in 95% of runs.
- **SC-005**: An agent gets the answer to "in which groups am I together with X" with one call.

## Assumptions

- What the database keeps (checked by the 27.x schema on a Linux profile and by the viberdb code; row values were not read, only rows by codes were counted):
    - `ChatRelation` (`ChatID`, `ContactID`, `PGRole`) - the link between a chat and a contact; it exists both for direct chats and for groups; the account owner is also part of chats as a contact. The table has no join and leave time.
    - `PGRole` - the role code. In the Viber 27.3 and 29.7 binary the roles are listed without explicit numbers, in the order 0..4: former member, member, admin, watcher, member with restrictions; the data agree with this (checked on live profiles 2026-12-23): in groups most members have 1, one or two members have 2 (usually the creator), in communities 1, 2 and 4 occur, codes 0 and 3 were not found. Medium confidence. No separate code for the group owner (creator) or the community superadmin was found; the community superadmin is probably also 2.
    - Rows of the account owner in `ChatRelation` do not always exist: in some groups and in all communities they are missing.
    - `Contact` - the name from the address book (`Name`), the name in Viber (`ClientName`), the number (`Number`), the address book contact flag (`ABContact`); some contacts have neither a name nor a number.
    - `ChatInfo.Flags` (value 4) - the group flag; communities and channels have extra fields (`PGType` and others), their meaning is not checked.
    - Viber keeps member joins and leaves as group service messages (checked on live profiles 2026-12-23 by the history, not reproduced with a test group); the message text has the Viber member identifiers (MID) separated by commas: 66 - the author added a member (medium-high confidence), 67 - the author added several members (one case, low confidence), 69 - an admin removed a member (medium-high), 77 - a member left by themselves, the first identifier is the author (medium-high), 65 - the meaning is not known, 0 - only in communities, placeholders without members. Viber does not write them fully on every machine of the account: on a profile that was not started for a long time only a small part of the events of another machine was found.
    - Schema 29.x (83 and 85): `ChatRelation` and `PGRole` are the same, the same codes occur (checked 2026-12-23).
- The data source is the decrypted copy of the database in the cache (specification 001); the group members are as Viber last wrote them on this machine, not on the Viber server.
- The member join time is not kept in `ChatRelation`; "when they joined" can be found from the Viber history events (FR-009) or, with the precision of the interval between updates, from the backup (FR-013).
- The number of messages and the time of the last one are counted by the same rules as in `stats` (specification 007): edits and reactions are not counted.
- The role codes and the membership service message codes are written to `docs/{en,ru}/schema.md` (014). The description of code 66 there as "deleted message" (and maybe the same reading in the viberdb code) is an error: 66 is a member addition; it is fixed together with the schema documentation (014) and the implementation of this feature.
- Fuzzy chat search by a member name (`chats --grep`) is described in specification 005; here it is an exact choice by one contact.
- Changing roles, inviting and removing members are not part of the feature: viberdb only reads (constitution, principle I).
