# Feature Specification: A chat filter for the backup copy, and removing what got into it

**Feature Branch**: `021-backup-chat-filter`

**Created**: 2026-12-26

**Status**: Implemented (2026-12-26); the kind `business` waits for task T017

**Input**: The owner (2026-12-26): "a chat filter for the backup (for example, only direct chats and groups, without business chats and channels; only chosen ones; all but some, and so on)"; "if something extra got into the backup, there must be a way to remove it".

## Clarifications

### Session 2026-12-26 (the owner)

- Q: A chat the filter excludes after it is already in the copy? -> A: It stays in the copy and is no longer updated; it leaves only by an explicit `forget` (proposed to the owner, accepted with "делай").
- Q: Removing what got into the copy? -> A: Yes: by the filter, by kind, a whole chat, what a source brought, the files alone.

## Research

- Kinds of chats in the database of 27.x and 29.x (`ChatInfo`): a group has bit 4 of `Flags`; a community or a channel has `PGType = 3` (Viber does not tell the two apart in `ChatInfo`); the rest are direct chats (one other person). The copy of the work machine (2026-12-26): 350 direct chats, 44 groups, 16 communities and channels.
- Business chats and bots: no column names them. Hypothesis: the other person of the chat has no phone number (`Contact.Number` empty, only `MID`): 47 of the 350 direct chats of the same copy. Not verified: to be checked on the test account (a business account and a bot) before `business` is promised.
- Viber trims communities by itself: on the first start with the merged database of the laptop (2026-12-26) it removed 1904 old posts in 11 communities and channels, and nothing in direct chats and groups. Communities are the main growth of the copy that the owner may not want: their posts and files.
- Chats of the copy and of a source are matched by `ChatInfo.Token` or the other person (spec 004), not by `ChatID`: ids differ between machines and installations. A chat name may be shared by several chats, and names change.
- `ViberdbOrigin(EventID, Token, Schema, Profile)` tells a message the copy never saw in the profile (`Profile = 0`) but not which source brought it.
- `forget` (spec 020) removes chosen messages from the copy, its files, the deletion journal of the cache and the given exports, with no bytes of the texts left; the chat record, its members and avatar stay.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Keep only the chats I want (Priority: P1)

The owner writes in `config.toml` which chats the copy keeps: kinds of chats, plus chats always kept and chats never kept. The next `backup` (and the service) follows it.

**Why this priority**: the request itself; communities are most of what the owner does not want in the copy.

**Independent Test**: a synthetic profile with two direct chats, a group and a community; with `kinds = ["direct", "group"]` and `exclude = [one direct chat]` a new copy has only the other direct chat and the group, and no files of the others.

**Acceptance Scenarios**:

1. **Given** `[backup] kinds = ["direct", "group"]`, **When** `backup` runs on a new copy, **Then** the copy has the direct chats and groups, their messages, files and avatars, and nothing of communities.
2. **Given** `exclude = ["Shop", 123]`, **When** `backup` runs, **Then** those chats are not taken, whatever their kind.
3. **Given** `kinds = []` and `include = ["Family"]`, **When** `backup` runs, **Then** the copy has only that chat.
4. **Given** a chat in both `include` and `exclude`, or `include` naming a chat whose kind is not in `kinds`, **When** `backup` runs, **Then** `include` wins.
5. **Given** no filter in the config, **When** `backup` runs, **Then** the copy is what it is now.
6. **Given** `--kinds`, `--include`, `--exclude` on the command line, **When** `backup` runs, **Then** they replace the config for this run only.
7. **Given** a name in the filter that matches no chat, or more than one, **When** `backup` runs, **Then** stderr says so once per run (no names of other chats, no text), and the run goes on.

---

### User Story 2 - The filter changes later (Priority: P1)

The owner adds a chat to `exclude` when it is already in the copy, or removes it from `exclude` later.

**Independent Test**: a copy with a chat; the chat excluded; new messages in Viber; `backup`; the old messages stay, the new ones are not taken; the chat included again; `backup`; the messages Viber still has are taken.

**Acceptance Scenarios**:

1. **Given** a chat already in the copy and now excluded, **When** `backup` runs, **Then** the copy keeps what it had of the chat, takes nothing new from it, and does not mark its messages deleted because the filter skips them.
2. **Given** an excluded chat included again, **When** `backup` runs, **Then** the copy takes what Viber has of it now; what Viber dropped meanwhile is not there.
3. **Given** `backup --follow` (the service), **When** only excluded chats changed in Viber, **Then** nothing is written to the copy.

---

### User Story 3 - See what the filter takes (Priority: P2)

Before changing the config the owner sees which chats fall into each kind and what the filter would keep.

**Acceptance Scenarios**:

1. **Given** the profile, **When** the owner runs `chats --kind community` (or `direct`, `group`, `business` when verified), **Then** the chats of that kind are listed, and `chats` shows the kind of each chat.
2. **Given** a filter, **When** the owner runs `backup DIR --dry-run`, **Then** it reports, per account, how many chats and messages the filter takes and skips, and which chats the copy has that the filter now skips; nothing is written.

---

### User Story 4 - Remove what got into the copy (Priority: P1)

Something the owner does not want is already in the copy: communities from before the filter, a chat, what a wrong `--add` brought, or files taking space.

**Independent Test**: a copy with a community, a direct chat and messages from a source; each removal below leaves the rest unchanged and no bytes of the removed texts in the files of the copy.

**Acceptance Scenarios**:

1. **Given** a filter, **When** the owner runs `forget DIR --excluded`, **Then** every chat the filter does not take leaves the copy.
2. **Given** `forget DIR --kind community`, **When** it runs, **Then** all communities and channels leave the copy.
3. **Given** every message of a chat leaves the copy (by any filter of `forget`), **When** `forget` runs, **Then** the chat itself leaves too: its record, members, changes of members and avatar.
4. **Given** `forget DIR --from-sources`, **When** it runs, **Then** the messages the copy never saw in the profile (brought by `--add`) leave the copy.
5. **Given** a copy made after this feature and `forget DIR --origin SOURCE`, **When** it runs, **Then** the messages that SOURCE brought and the profile never had leave the copy.
6. **Given** `--files-only` with any filters, **When** `forget` runs, **Then** the copied files and thumbnails of the chosen messages leave the copy and the messages stay; the next `backup` does not copy those files again.
7. **Given** a forgotten chat that the filter still takes and Viber still has, **When** `forget` ends, **Then** it warns that the next `backup` brings the chat back and names the setting that prevents it (`exclude`).
8. **Given** `--dry-run`, **When** `forget` runs, **Then** it reports the counts (chats, messages, files, bytes) and changes nothing.

### Edge Cases

- A chat in the profile that changes kind (a direct chat turned into a group by adding a person): the kind of the profile now decides; what the copy already has stays.
- A chat known by id in the filter on another machine: ids are of the profile of this machine; the filter matches by id only there, and by name everywhere; stderr says when an id matches no chat.
- The same chat kept by one account and excluded in another: the filter applies to every account; per-account filters are not part of this feature.
- A message forwarded from an excluded chat into a kept one: it is a message of the kept chat and stays.
- `--add` of a source with an excluded chat: nothing of that chat comes in.
- `forget` while `backup --follow` runs: it waits for the lock of the copy (as in spec 020).
- `--files-only` on a message whose file is also used by a kept message (same file name in `files/`): the file stays.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST tell the kind of each chat: `direct`, `group`, `community` (communities and channels) by the research; `business` only after the hypothesis is verified on the test account (until then the kind is not offered).
- **FR-002**: `[backup]` in `config.toml` MUST accept `kinds` (a list of kinds; absent: all kinds), `include` and `exclude` (lists of chat names or ids); a chat MUST be taken when it is in `include`, or its kind is in `kinds` and it is not in `exclude`.
- **FR-003**: `backup` MUST accept `--kinds K,...`, `--include CHAT` and `--exclude CHAT` (repeatable); given on the command line, the three replace those of the config for that run.
- **FR-004**: A chat the filter does not take MUST NOT be added to or updated in the copy: no messages, files, thumbnails, avatars or member changes; the messages the copy already has of it MUST stay unchanged and MUST NOT be marked deleted because of the filter (the record of such a chat, its name and members, follows the profile).
- **FR-005**: `backup --add` MUST apply the filter to the sources as well.
- **FR-006**: `backup --follow` and the service MUST NOT write the copy when only chats the filter does not take changed.
- **FR-007**: A name or id in the filter that matches no chat, or a name that matches more than one, MUST be reported on stderr once per run without the names of other chats; the run MUST go on.
- **FR-008**: `chats` MUST show the kind of each chat and `chats --kind` MUST accept every kind of FR-001; `backup --dry-run` MUST report, per account, the chats and messages the filter takes and skips, and the chats of the copy the filter now skips, and write nothing.
- **FR-009**: `forget` MUST accept `--excluded` (every chat of the copy the current filter does not take), `--kind K` (repeatable), `--from-sources` (messages the copy never saw in the profile) and `--origin SOURCE` (messages that SOURCE brought, for copies that record it), combined with the filters of spec 020 (all must hold).
- **FR-010**: When every message of a chat leaves the copy, `forget` MUST remove the chat as well: its record, its members and their changes, and its avatar file when no other chat or contact of the copy uses it.
- **FR-011**: `forget --files-only` MUST remove only the copied files and thumbnails of the chosen messages (a file still used by a message that stays is kept) and MUST record them as removed by the owner, so that `backup --check` does not report them missing and `backup` does not copy them again.
- **FR-012**: `backup --add` MUST record which source brought a message the profile does not have, so that `forget --origin` can find it later; a source MUST be named in `forget --origin` the way it was given to `--add` (its path) or by the identity the copy recorded for it, shown by `info --backup`.
- **FR-013**: After a `forget` that removed a chat the filter still takes, it MUST warn on stderr that the next `backup` brings the chat back while Viber has it, and name `exclude`.
- **FR-014**: Removal MUST leave no bytes of the removed texts in the files it changed, as in spec 020 (FR-003, FR-005).
- **FR-015**: The documentation (en, ru), `llms.txt` and the skill MUST describe the filter, the kinds, the new options of `forget`, and that an agent changes the filter or runs `forget` only when the owner asks.

### Key Entities

- **Chat kind**: `direct`, `group`, `community`, `business` (when verified), told from the database of Viber.
- **Chat filter**: `kinds`, `include`, `exclude`; from the config or the command line.
- **Origin of a message**: the profile, or the source of `--add` that brought it (recorded from this feature on).

## Success Criteria *(mandatory)*

- **SC-001**: With `kinds = ["direct", "group"]`, a copy made from a profile with communities has no message, file or avatar of a community (checked on a synthetic profile).
- **SC-002**: Without a filter in the config, the copy is byte-for-byte what it is without this feature (golden outputs unchanged).
- **SC-003**: After `forget --kind community` on the copy of the work machine, the copy has no community and its size drops by what their messages and files took; direct chats and groups are unchanged (counts compared before and after).
- **SC-004**: After any removal, no file of the copy contains the removed texts (a search for a marker text in the tests).
- **SC-005**: The service with a filter that skips communities writes the copy no more often than the kept chats change (checked by a test with changes in an excluded chat only).

## Assumptions

- The filter is for the backup copy only: the cache follows Viber (spec 001), and `chats`, `messages`, `search`, `export` and MCP read the profile or the copy as they are.
- Removal is only by an explicit command; the filter itself never removes anything from the copy.
- Copies made before this feature have no record of which source brought a message: for them `--from-sources` works and `--origin` does not (it says so).
- Community and channel stay one kind: Viber does not tell them apart in `ChatInfo`; a finer split needs research and is not part of this feature.
- The constitution holds: viberdb never writes into the Viber profile (I); the filter and `forget` change only the copy and what the owner names (II); names of chats in stderr are those the owner wrote in the filter (II).
