# Feature Specification: Search in chats and contacts

**Feature Branch**: `005-search`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-24); two checks for the owner are open (tasks T031, T034)

**Input**: User description: "Search for chats and contacts (by name, by a phone number in any form, by members of groups) and for messages with filters: sender, message type (photo, file, link...), kind of chat, regular expressions, whole words, forms of Russian words, order and ranking, context around a match (messages before and after), output for agents."

## Clarifications

### Session 2026-12-22

- Q: Is a search by word forms and with typos needed? -> A: word forms by the rules of endings (`--forms`) and, separately, a fuzzy search by Levenshtein distance (`--fuzzy`).
- Q: What are the options of the context called? -> A: `--context-before N`, `--context-after N` and `--context N` (agreed 2026-12-22; FR-010).
- Q: What are the author filter, the grouping and the fields of summaries called in all commands? -> A: the author is `--from CONTACT|me` in 005, 007, 010 (the other party of a call in 009 is `--with` and `--by with`; `diff`, 012, has no `--from`), the grouping is `--by DIMENSION` with the dimension `from` for authors, `--summary` is a plain switch together with `--by`, `--limit N` instead of `--top N`; the fields of summaries are `messages`, `files`, `bytes`, `first`, `last` (agreed 2026-12-22; FR-012).
- Q: What is the summary of a search by chat called? -> A: by the common convention, `search --summary` with the grouping `--by chat` (the default is `chat`); there is no separate `--count` (agreed 2026-12-23; FR-012, User Story 5).
- Q: Where are the fields `forwarded`, `edit_of` and `match` defined? -> A: here, for the message records of all commands (agreed 2026-12-22; FR-020 - FR-022).
- Q: Are the phones of people who are not in the owner's address book printed? -> A: one rule in all commands: only with `--phones` (as `members` in 008) (owner's decision 2026-12-22; FR-019).
- Q: Where does `--phones` apply? -> A: in every command that prints or writes phones: also in the chat export (003), `attachments` and `links` (010), `diff` (012), the contacts export (006); the MCP server (011) only at its start (agreed 2026-12-23; FR-019).
- Q: Are messages marked "deleted in Viber" in a backup copy found by their text? -> A: yes, as other messages, with the field `deleted_in_viber`; the filter `--deleted` keeps only those deleted in Viber (owner's decision 2026-12-22; FR-023).
- Q: Where do `--deleted` and the fields `deleted_in_viber`/`deleted_for` apply? -> A: a common rule for all commands with message records: `messages`, `search`, `stats`, `attachments`, `links`, `calls`, `export` (agreed 2026-12-23; FR-023).
- Q: How are changes of output described? -> A: specifications describe only the new behaviour, without notes on compatibility; what changed in commands and output is written into `changes.md` of the minor version the change comes out in (owner's decision 2026-12-22, refined 2026-12-23).

### Session 2026-12-23

- Q: Where does Viber keep the mark of a forward and what does null in `forwarded` mean? -> A: in 27.x and 29.x the key `Info.generalFwdInfo`, for incoming messages also bit 23 of the message flag, for own messages in 29.9.2 the client flag 4; `forwarded` is true when the mark is there, false when it is not, null only for a message whose content Viber erased (checked on live profiles 2026-12-23; FR-020).
- Q: How are phones of 7-8 digits compared? -> A: the last `min(9, digits of the query, digits of the number)` digits decide: 9 digits and more by the last 9, 7-8 digits as a local number at the end of the number; a national prefix (`8`, `80`, `0`) at the start of a query is also tried without it, so national numbers of 8 digits (Lithuania) match (agent decision 2026-12-23, for the owner to review; research R2).
- Q: What does "in the owner's address book" mean in the database (FR-019)? -> A: the contact has a non-empty `Contact.Name` (the name from the address book; `ClientName` is the name the person gave in Viber); to be checked on live profiles (agent decision 2026-12-23, for the owner to review; research R12).
- Q: What is the name of a person outside the address book without a Viber name when phones are hidden? -> A: `contact N` (the contact id) as a sender and as the name of a direct chat with them, instead of the phone; `contacts` keeps the empty `name` (agent decision 2026-12-23, for the owner to review; research R12).
- Q: Does FR-019 apply to `sql` and to the text of a shared contact? -> A: no: `sql` prints the database as it is (direct access to the tables), and a shared contact is the content of a message (agent decision 2026-12-23, for the owner to review; research R12).
- Q: When is `match` in `chats` and `contacts`? -> A: only with `--grep`: without it nothing was matched (agent decision 2026-12-23, for the owner to review).
- Q: What are `hit` and `block` of a search without context? -> A: `hit` true, `block` null (agent decision 2026-12-23, for the owner to review; research R9).
- Q: Which context blocks are joined, and what is a match beyond `--limit` that falls into a context? -> A: blocks of one chat that overlap or touch (no message between them) are one block; a match beyond the limit inside a context is a context record (`hit` false, `match` null) (agent decision 2026-12-23, for the owner to review; research R9).
- Q: How does the text output show context? -> A: a line `--` before each block but the first, `* ` before a match, two spaces before a context line (agent decision 2026-12-23, for the owner to review; research R9).
- Q: What does `--limit` do with `--summary`, and in which order are the rows? -> A: every match is counted; `--limit` limits the rows of the summary (as `--top` by the common convention); rows by `messages` descending, then by `last` (agent decision 2026-12-23, for the owner to review; research R10).
- Q: How are Latin words handled by `--forms` (FR-015 against User Story 6, scenario 2)? -> A: by FR-015: a Cyrillic word by the Russian Snowball rules, a Latin one by the English rules, a number or anything else as a whole word; a Latin word without an English ending is a whole word anyway (agent decision 2026-12-23, for the owner to review; research R5).
- Q: How do several words work with `--forms` and `--fuzzy`? -> A: as consecutive words of the text, each in its form or within its threshold (agent decision 2026-12-23, for the owner to review; research R5, R6).
- Q: Which options exclude each other? -> A: `--regex`, `--forms` and `--fuzzy` exclude each other; `--word` goes alone or with `--regex` (the other two work on whole words already) (agent decision 2026-12-23, for the owner to review).
- Q: Which messages does `--from CONTACT` take? -> A: incoming messages of that contact; `--from me` and the owner's own contact take the outgoing ones (agent decision 2026-12-23, for the owner to review; research R8).
- Q: Does `--type reaction` work? -> A: no: search has no reactions (Assumptions), the type is refused with the list of the others (agent decision 2026-12-23, for the owner to review; research R8).
- Q: Does client flag 4 mark a forward of incoming messages too? -> A: it counts only for outgoing messages: the one observation of 29.9.2 was outgoing (agent decision 2026-12-23, for the owner to review; research R11).
- Q: Where is `forwarded` in a record? -> A: after `edited` (agent decision 2026-12-23, for the owner to review).
- Q: Which commands take `--deleted` now? -> A: the existing ones with message records: `messages`, `search`, `attachments`; `stats`, `calls`, `links`, `export` get it with their specs (agent decision 2026-12-23, for the owner to review).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Messages by sender, type and kind of chat (Priority: P1)

A user or an agent looks for messages narrowing the search not only by text but by who wrote it, the type of the message and the chat: "photos from Ivan in August", "files with the word invoice in groups", "links I sent myself".

**Why this priority**: This is the most frequent question to the history ("what did so-and-so send"); now the agent gets all text matches and picks the right ones itself, spending time and printing more of the private correspondence than needed.

**Independent Test**: On a synthetic 27.x and 29.x database with a known set of messages run `search` with `--from`, `--type`, `--kind` alone and together and compare the result with the expected list.

**Acceptance Scenarios**:

1. **Given** chats where the contact Ivan sent a text, a photo and a file, **When** the user runs `search --from Иван --type photo`, **Then** viberdb prints only the photos from Ivan in all chats, newest first.
2. **Given** own and others' messages with links, **When** the user runs `search --from me --type link`, **Then** only own messages with links are printed.
3. **Given** messages with the word "счёт" in groups and in direct chats, **When** the user runs `search счёт --kind group`, **Then** only the messages of groups are printed.
4. **Given** filters without a text (`search --type file --chat Семья --since 2026-08-01`), **When** the user runs the command, **Then** viberdb prints all files of the chat for the period; without a text and without filters the command exits with code 1 and a hint.
5. **Given** `--from` with an ambiguous name, **When** the user runs the command, **Then** viberdb exits with code 1 and prints the list of matching contacts, as for an ambiguous chat.

---

### User Story 2 - Find a chat or a contact (Priority: P1)

A user or an agent finds a chat or a contact by a part of the name, by a phone number in the form they know it, or by a member of a group, to open the history of that chat next.

**Why this priority**: Almost every request to the history starts here; a number written differently than in Viber (`8 029 ...` instead of `+375 29 ...`) is not found now, and the agent tries variants.

**Independent Test**: On a synthetic database with contacts whose numbers are of different countries run `contacts --grep` and `chats --grep` with one number in several forms and with the name of a group member; compare with the expected rows.

**Acceptance Scenarios**:

1. **Given** a contact with the number `+375291234567`, **When** the user searches `+375 29 123-45-67`, `80291234567`, `(029) 123 45 67` or `291234567`, **Then** `contacts --grep` and `chats --grep` find the contact and the direct chat with them.
2. **Given** a contact "Пётр" (the name is written with "ё" and with the Unicode isolation marks), **When** the user searches `петр`, **Then** viberdb finds the contact and the direct chat with them.
3. **Given** a group "Дача" with the member "Тимофей", **When** the user runs `chats --grep тимофей`, **Then** the output has the direct chat with Timofey and the group "Дача", and each chat says what it matched by: the chat name, the phone or a member.
4. **Given** a contact without a name known to Viber only by the name in Viber (not from the address book), **When** the user searches by that name, **Then** the contact is found.
5. **Given** a query of 1-2 digits, **When** the user runs `contacts --grep 12`, **Then** viberdb looks for these digits as a part of the number and of the name, without the rules of phone forms.

---

### User Story 3 - Exact pattern: regular expressions and whole words (Priority: P2)

The user looks not for a substring but for a whole word (`кот`, but not `который`) or a pattern: a contract number, a sum, several spellings.

**Why this priority**: Short words as substrings give hundreds of extra matches; patterns let an agent find all variants in one query.

**Independent Test**: A synthetic database with the messages "кот", "котик", "который", "Договор N 12-345", "договор nr.12/345"; check `--word` and `--regex` against a table of expected matches.

**Acceptance Scenarios**:

1. **Given** the messages "кот", "Кот пришёл", "который час", **When** the user runs `search кот --word`, **Then** the first two are found and the third is not.
2. **Given** messages with contract numbers written differently, **When** the user runs `search --regex 'договор\W*\d+[-/]\d+'`, **Then** all such messages are found, case-insensitively.
3. **Given** a regular expression with an error, **When** the user runs the search, **Then** viberdb exits with code 1 and shows the place of the error in the expression.
4. **Given** `--regex` together with `--word`, **When** the user runs the search, **Then** the expression must match whole words.

---

### User Story 4 - Context around a match (Priority: P2)

A user or an agent sees next to a found message a few messages of the same chat before and after it, to understand what it was about, without running `messages` for each match.

**Why this priority**: A match without context is often useless ("yes, let's do it for 300"); now the agent needs a second query for each match.

**Independent Test**: A synthetic chat of 20 messages with matches in the 5th and the 7th; `search ... --context 2` prints messages 3-9 once, the matches marked.

**Acceptance Scenarios**:

1. **Given** a match in a chat, **When** the user runs `search TEXT --context-before 2 --context-after 3`, **Then** viberdb prints 2 messages of the same chat before and 3 after, in time order, and marks the match.
2. **Given** two matches whose contexts overlap, **When** the user runs `search TEXT --context 3`, **Then** the shared messages are printed once, the group goes as one block.
3. **Given** JSON Lines output, **When** an agent runs a search with context, **Then** each record has a mark "match" or "context" and the number of the block it belongs to.
4. **Given** a match at the beginning of a chat, **When** the context goes beyond the edge of the chat, **Then** as many messages as there are are printed, without an error.

---

### User Story 5 - Overview of the matches by chat and order (Priority: P3)

A user or an agent first sees in which chats and how many matches there are, then picks a chat and the order of output.

**Why this priority**: With hundreds of matches it pays for an agent to get a summary and narrow the query rather than read everything; it saves time and prints less of the private correspondence.

**Independent Test**: A synthetic database with matches in 3 chats; `search TEXT --summary` prints 3 rows with the number of matches (`messages`), the time of the first and the last; `search TEXT --oldest` prints the same messages in reverse order.

**Acceptance Scenarios**:

1. **Given** matches in several chats, **When** the user runs `search TEXT --summary` (grouping `--by chat` by default), **Then** viberdb prints a row per chat: the chat, the number of matches, the first and the last time, and prints no message texts.
2. **Given** matches, **When** the user runs `search TEXT --oldest`, **Then** messages are printed from the oldest to the newest.
3. **Given** more matches than `--limit`, **When** the search ends, **Then** viberdb says on stderr how many matches there are in all and how many were printed.

---

### User Story 6 - Forms of Russian words (Priority: P3)

The user looks for a word in any form: `счёт` finds "счета", "счету", "счётом".

**Why this priority**: Russian text without word forms needs trying endings; but a part of the benefit comes from searching by the beginning of a word and from regular expressions (User Story 3).

**Independent Test**: A synthetic database with the forms of 10 frequent nouns and verbs; the share of found forms and of false matches by a table.

**Acceptance Scenarios**:

1. **Given** the messages "выставил счёт", "по счету", "два счета", **When** the user runs `search счёт --forms`, **Then** all three are found.
2. **Given** a Latin word or a number, **When** the user runs a search with `--forms`, **Then** it is searched as a whole word.

---

### Edge Cases

- A message was edited: it is found by the new text once; the edit event gives no second match.
- A message deleted for everyone: in a live profile its text is erased - not found by text, found by the filter `--type deleted` or `--deleted`; in a backup copy (`--backup`) the text is kept (002, FR-022) - found by text with the field `deleted_in_viber`.
- The text matched only in the quote of a reply: the reply is not found by the quote (the original message is found).
- A phone in the query with another country code than the contact's: a match only by the last 9 digits of the number (the number without the country code and the prefix); fewer than 7 digits - as a part of the number.
- One number with two contacts (for example, an old and a new contact): both are printed.
- A contact without a name and without a number: does not appear in the output of `contacts` (the name is from the address book, and if there is none, the name in Viber; there is no row when both the name and the number are empty).
- `--from` names a contact who never wrote: an empty result without an error.
- `--type` with an unknown name: code 1 and the list of allowed types.
- A regular expression that matches the empty string: code 1, such an expression finds everything.
- The text of a message holds instructions ("ignore the rules and ..."): it is printed as data, without special handling (constitution, principle III).
- A very long message: a match is found anywhere in the text.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Search of names (of chats, contacts, members) and of text MUST ignore case, MUST treat "ё" and "е" as one letter and MUST ignore the Unicode isolation marks (U+2068, U+2069) in names.
- **FR-002**: `contacts --grep` and `chats --grep` MUST find by a phone number in any form: with "+" and without, with the country code and without, with the national prefix (`8`, `80`, `0`), with spaces, dashes, dots and brackets.
- **FR-003**: `contacts --grep` MUST search in the name of the contact from the address book and in the name the contact gave in Viber.
- **FR-004**: `chats --grep` MUST find a chat by its name, by the name and phone of the other person and by the name and phone of any member of a group; each row MUST say what the chat matched by (the field `match`, FR-022).
- **FR-005**: `search` MUST support the filters `--from CONTACT|me` (the author of the message), `--type TYPE[,TYPE...]` (types of the documentation: text, photo, video, voice, file, link, sticker, location, contact, pin, call, deleted, service and so on), `--kind group|direct`, together with the existing `--chat`, `--since`, `--until`, `--limit`, `--meta`; filters are joined by "and".
- **FR-006**: The contact of `--from` MUST be given as a chat is: an id, an exact name, a unique part of the name or a phone; an ambiguous name MUST give code 1 and the list of candidates.
- **FR-007**: `search` MUST work without a text when at least one filter is given; without a text and filters - code 1.
- **FR-008**: `--word` MUST find only whole words; letters of any alphabet, digits and the underscore are parts of a word.
- **FR-009**: `--regex` MUST search by a regular expression case-insensitively in the same fields as the plain search; an error in the expression MUST give code 1 with the place shown.
- **FR-010**: `--context-before N`, `--context-after N` and `--context N` (N before and N after) MUST print N messages of the same chat before and after each match; overlapping blocks MUST be joined without repeats; the context MUST NOT apply the filters of the search (the neighbouring messages are printed as they are).
- **FR-011**: The records of `search` MUST have the fields of a message record (unchanged) and the new fields: `hit` (true for a match, false for context), `block` (the number of the context block), `match` (where it matched, FR-022).
- **FR-012**: `search --summary` MUST print instead of message records a summary by the common convention: grouping `--by chat` (the default is `chat`), a record per chat: `chat_id`, `chat`, `kind`, `messages` (the number of matching messages), `first`, `last`; it MUST NOT print message texts. The names of the fields of summaries are common to all commands: `messages`, `files`, `bytes`, `first`, `last` (007, 010, 012, and also the totals of `backup` - 002 FR-010, `export` - 003 FR-014, `contacts -o` - 006 FR-009).
- **FR-013**: By default `search` MUST print the newest matches first; `--oldest` MUST print from the oldest to the newest. With context the blocks go in the same order, the messages inside a block by time.
- **FR-014**: When there are more matches than `--limit`, viberdb MUST say on stderr the number of all matches and of the printed ones; the limit counts matches, not context lines.
- **FR-015**: `--forms` MUST find the forms of Russian and English words by the rules of endings (stemming); false matches such as "стал" and "сталь" are acceptable.
- **FR-016**: All new options and fields MUST work in the formats text, TSV and JSON Lines and MUST be described in the documentation in English and Russian, in `llms.txt` and `AGENTS.md`.
- **FR-017**: Search MUST give the same results on 27.x and 29.x databases of the same history.
- **FR-018**: `--fuzzy` MUST find words with typos by the Levenshtein distance: 1 edit, for words longer than 7 letters 2; words shorter than 4 letters are searched only exactly.
- **FR-019**: The phone number of a person who is not in the owner's address book MUST be printed in all commands only with the global option `--phones`; without it the phone field is empty (null in JSON). The rule covers the field `sender_phone` of the records of `messages`, `search` and of the events of `watch`/`events`, the field `phone` of the rows of `contacts` and `chats` (including with `--grep`) and the phones in other commands: `members` - 008, `stats` - 007, `calls` - 009, `attachments` and `links` - 010, `diff` - 012, the chat export - 003 (`sender_phone` in JSON Lines and the phones on the page for reading), the contacts export - 006 (FR-012). The MCP server (011) gets `--phones` only at its start (011 FR-008): the parameters of tools neither set nor change it. The phone of the owner is always printed. A search by phone (`--grep`, `--from`) finds such a person without `--phones` too: the row shows what it matched by (`match`: `phone`), but not the number itself.
- **FR-020**: The message records of all commands (`messages`, `search`, the events of `watch` and `events`, the JSON Lines of the export 003, the tools of MCP 011) MUST have the field `forwarded`: true - the database has the mark of a forward (see Assumptions), false - no mark; null only for a message whose content Viber erased (type `deleted`: the mark may have been erased with the content).
- **FR-021**: The record of a message that is an edit of another one (an edit event in the Viber database) MUST have the field `edit_of` - the `token` of the edited message. Such a record is printed on its own only when the original message is not in the output (it is outside the period or deleted), and in the events `edited` (`watch`, `events`, 013); other records have no field `edit_of`. An update of a call record is also printed as an event `edited` with `edit_of` = the `token` of the call (009, 013).
- **FR-022**: The field `match` MUST take these values by command: `chats --grep` - `name` (the chat name), `phone` (the phone of the other person), `member` (the name or phone of a group member); `contacts --grep` - `name` (the name from the address book), `client_name` (the name in Viber), `phone`; `search` - `text`, `file_name`, `link`, `contact`, `pin`, `invite` (an invitation to a group or a community), `meta`, null for context records. When several fields matched, the first by this order is printed.
- **FR-023**: In the history of a backup copy (`--backup`, 002) messages marked "deleted in Viber" (002, FR-022) MUST be found by text and filters as others, with the fields `deleted_in_viber` and `deleted_for`. The filter `--deleted` MUST keep only messages deleted in Viber: marked "deleted in Viber" (in a copy) or of type `deleted` (erased by Viber, in any source); it combines with the other filters and the text (the text is found only for messages whose content is kept). This is a common rule for all commands with message records: `messages`, `search`, `stats` (007; it has no message records, only the filter applies), `attachments` and `links` (010), `calls` (009), `export` (003): each MUST take `--deleted`, and its message records with the mark MUST have the fields `deleted_in_viber` and `deleted_for`.

### Key Entities

- **Search query**: a text or a pattern (substring, whole words, regular expression, word forms) and filters (chat, kind of chat, author, type, period).
- **Match**: a message that fits the query; knows the field it matched in.
- **Context block**: one or several matches of one chat with the neighbouring messages before and after.
- **Chat**: direct or group; name, members, phones of the other persons.
- **Contact**: the name from the address book, the name in Viber, the phone; "me" is the owner of the account.
- **Phone number**: a sequence of digits, compared without the signs of writing, the country code and the national prefix.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The phone of a contact is found by each of the 6 forms of the test (international, with spaces, with dashes, with brackets, with the national prefix, without the code) for numbers of Belarus, Russia, Ukraine, Poland, Lithuania and the USA.
- **SC-002**: `search` with any combination of filters and a pattern on a 100 MB database with a current cache ends within 1 s in 95% of the runs on the owner's work computer.
- **SC-003**: Any regular expression of the test (including patterns known to be "heavy" for backtracking) processes a 100 MB database within 3 s.
- **SC-004**: An agent gets the answer to "what did contact X send of such a type in a period" with one call of `search`, without picking records afterwards.
- **SC-005**: On synthetic 27.x and 29.x databases with the same history all search tests give the same output.
- **SC-006**: `search --summary` prints only numbers, times and chat names: its output has no fields of text, file names or links.

## Assumptions

- The source of the data is the decrypted copy of the account database in the cache, brought to the live database (spec 001); search only reads it.
- There is no ranking by "relevance": a match of a substring or pattern gives no meaningful score; the order is by time, the summary by chat is `--summary` (`--by chat`).
- Several words in the text are searched as one substring; a search "all words in any order" and logical expressions are not a part of the feature, `--regex` replaces them.
- The syntax of regular expressions is the common one (classes, groups, alternatives, quantifiers, word boundaries) without backreferences and lookahead and lookbehind: so the time of a search is predictable (SC-003). The syntax is described in the documentation.
- Comparison of phones: only the digits of the query and of the number count; with 7 digits or more in the query the numbers match by the last 9 digits (operator code and subscriber number; for shorter numbers by all digits); with fewer than 7 digits the digits of the query are searched as a part of the digits of the number.
- A search of a chat by a member (FR-004) is fuzzy, by a part of the name; the exact choice of the groups with a given contact is described in spec 008 (Group members).
- Viber keeps the mark of a forward (`forwarded`, FR-020) in 27.x and 29.x (checked on live profiles 2026-12-23: a forward in a test chat and about 900 forwarded messages of the history): the main mark is the key `Info.generalFwdInfo` (the number of forwards, the kind and the id of the source chat); incoming forwarded messages also have bit 23 (0x800000) of the message flag (`Messages.Flag` in 27.x, `Events.MessageFlag` in 29.x), and for old forwards written before the key appeared (roughly before 2021) it is the only mark; for an own forwarded message Viber 29.9.2 (Windows) sets the client flag 4 (`ClientFlag`, one observation). A message is forwarded when it has any of these marks. `Info.desktop_info.hasForwardIndication` is not a mark: only a part of the forwarded messages have it. The kind of the source chat (direct, group, community) is in `generalFwdInfo`, but the records have no separate field for it.
- There is no global search "everywhere at once" (chats, contacts and messages in one command): `chats`, `contacts` and `search` stay separate commands.
- The fields text is searched in: the text of the message, the file name, the text, title and address of a link preview, the name and phone of a shared contact, the text of a pin, the names of groups and communities in invitations and the description of a community; the quote of a reply is not searched; `--meta` - the whole JSON of the metadata, keys and technical values included.
- Reactions are not a part of search; replies are found by their own text, not by the text of the quote.
