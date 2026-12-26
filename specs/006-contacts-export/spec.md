# Feature Specification: Address book export

**Feature Branch**: `006-contacts-export`

**Created**: 2026-12-22

**Status**: Implemented (2026-12-27); imports into address books to be checked (task T007)

**Input**: User description: "Address book export: Viber contacts to vCard and CSV - which fields exist (names, phones, maybe avatars), choice of contacts, import back into phones and mail programs."

## Clarifications

### Session 2026-12-22

- Q: Which contacts are exported by default? -> A: only the ones from the owner's address book; all contacts known to Viber - with a separate parameter `--all-known`.
- Q: What are the new contact fields called? -> A: `client_name` (the name in Viber), `birthday` (birthday), `in_address_book` (whether the contact is in the address book) - in CSV and in the `contacts` output (agreed 2026-12-22; FR-003, FR-011).
- Q: Can vCard and CSV be written to stdout (`-o -`)? -> A: no: the export always writes to a file, stdout gets only the summary in text, TSV and JSON Lines formats (constitution, V) (owner decision 2026-12-23; FR-013 removed).
- Q: Does the export work with `--backup`? -> A: yes: contacts and photos come from the backup, which includes avatars (002, FR-028) (owner decision 2026-12-23; FR-014).
- Q: What does `--force` do? -> A: one rule in all commands, as in `decrypt -o`: an existing file of the same kind that viberdb writes (vCard or CSV) is replaced; any other file - only with `--force` (owner decision 2026-12-22; FR-008).
- Q: What is `id` in CSV? -> A: the contact number in the database (`ContactID`): the same value as `id` in the `contacts` output and `contact_id` in the records of other commands; the internal Viber identifier (MID) is not part of the export (agreed 2026-12-23; FR-003).
- Q: Are the numbers of people who are not in the owner's address book written? -> A: one rule in all commands (005 FR-019): only with `--phones`; this applies only to the export with `--all-known` (owner decision 2026-12-22; FR-012).

### Session 2026-12-23

- Q: Where are the avatars, and is the birthday filled in? -> A: the contact avatar is the file `<account>/Avatars/<Contact.DownloadID>` (JPEG without an extension), the group picture is `<account>/Icons/<ChatInfo.IconID>.jpg`; the birthday `Contact.DateOfBirth` in the form `YYYY-MM-DD` is filled in for about 10% of contacts (checked on live profiles 2026-12-23; FR-002, FR-007).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Contacts into a phone or a mail program (Priority: P1)

The owner saves the Viber contacts to a vCard file and imports it into the address book of a phone, a mail program or a cloud address book: for example, after losing the phone, when only the computer with Viber Desktop is left.

**Why this priority**: This is the main point of the feature: to bring the phones and names of people back to where they are used; now they can only be read in `contacts` and copied by hand.

**Independent Test**: `viberdb contacts -o contacts.vcf`, import the file into Google Contacts, macOS Contacts, Android and Thunderbird; compare the number of contacts, the names and the phones with `viberdb contacts --format json` with the same choice.

**Acceptance Scenarios**:

1. **Given** a profile with contacts, **When** the owner runs `contacts -o FILE.vcf`, **Then** viberdb writes one vCard file, readable only by the owner, with one card per contact: name, phone in the international format, birthday if it is known, and the label "Viber".
2. **Given** a contact that has one name in the address book and another name in the Viber profile, **When** the owner exports the contacts, **Then** the card name is the name from the address book, and the name from Viber is written as a nickname.
3. **Given** a file that was already imported, **When** the owner exports the contacts again and imports the new file into a program that matches cards by identifier, **Then** each contact has the same card identifier as in the previous file, and the program can update the cards instead of creating duplicates.
4. **Given** `FILE` inside the Viber profile, **When** the owner runs the export, **Then** viberdb refuses and writes nothing.

---

### User Story 2 - Contacts table (Priority: P2)

The owner saves the contacts to CSV to open them in a spreadsheet program or to process them with a script.

**Why this priority**: Needed less often than vCard: to view, clean up and check the address book; for scripts there is already `contacts --format tsv`, CSV adds convenience for spreadsheet programs.

**Independent Test**: `viberdb contacts -o contacts.csv`, open the file in LibreOffice Calc and Excel with a double click; check the column headers, the Cyrillic text and the number of rows.

**Acceptance Scenarios**:

1. **Given** a profile with contacts, **When** the owner runs `contacts -o FILE.csv`, **Then** viberdb writes a table with a header row and one row per contact: `id`, `name` (the name from the address book), `client_name` (the name in Viber), `phone`, `birthday`, `in_address_book`.
2. **Given** a name with a comma, quotes or a line break, **When** the owner opens the CSV in a spreadsheet program, **Then** the name takes one cell without distortion.

---

### User Story 3 - Only the needed contacts (Priority: P3)

The owner exports not all contacts but a part of them: by a part of the name or phone, the members of one chat, or the people with whom there was a conversation.

**Why this priority**: The full export covers most cases; the choice is needed so that hundreds of random people from large groups do not end up in the phone.

**Independent Test**: `viberdb contacts --chat "Home" -o house.vcf` and `viberdb contacts --grep "plumb" -o plumbers.vcf`; compare the result with `chats` and `contacts --grep`.

**Acceptance Scenarios**:

1. **Given** `--grep TEXT`, **When** the owner exports the contacts, **Then** the file gets the same contacts that `contacts --grep TEXT` prints.
2. **Given** `--chat CHAT`, **When** the owner exports the contacts, **Then** the file gets the members of this chat, except the owner.
3. **Given** `--with-messages`, **When** the owner exports the contacts, **Then** the file gets only the contacts from whom or to whom there is at least one message.

---

### User Story 4 - Contact photos (Priority: P3)

The owner also moves into the address book the contact photos that Viber saved in the profile.

**Why this priority**: Nice, but not required; photos make the file tens of times larger, and not all programs import them.

**Independent Test**: `viberdb contacts --photos -o contacts.vcf`, import into macOS Contacts and Android; check the photos of several contacts.

**Acceptance Scenarios**:

1. **Given** a contact whose photo is in the Viber profile, **When** the owner exports with `--photos`, **Then** the vCard card contains this photo.
2. **Given** an export without `--photos`, **When** the owner opens the file, **Then** it has no photos.

---

### Edge Cases

- A contact without a phone (a community member with a hidden number): does not go into vCard (a card without a phone cannot be imported anywhere), goes into CSV with an empty phone; the number of skipped contacts goes to stderr.
- A contact without a name: in vCard the name is the phone; in CSV the name cells are empty.
- Names with invisible text direction isolation marks (U+2068, U+2069) and control characters: these characters are removed, the rest of the text is kept.
- The account owner: not exported, except with an explicit `--grep` by the owner's name or phone.
- A phone in the Viber data without "+" or with spaces: written in the international format "+digits"; if the number does not look like a phone, it is written as is and counted in stderr.
- The contact photo is not in the profile, or the file is not an image: a card without a photo, the number of such contacts goes to stderr.
- `FILE` already exists: a vCard or CSV file is replaced (the common `--force` rule, as in `decrypt -o`); any other file is replaced only with `--force`.
- The `FILE` extension is not `.vcf` and not `.csv`: an error with a hint; the format can be set explicitly.
- `-o -`: exit code 1 with an explanation that the export writes only to a file.
- `--plain FILE`: the export works; photos are not available (no profile), a warning in stderr.
- `--backup DIR`: the export works; photos come from the backup avatars (002, FR-028).
- Empty choice: the file is not created, a warning in stderr, exit code 0.
- The profile has several accounts: the contacts of the account chosen by `--account` are exported.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: viberdb MUST write the account contacts to a vCard file that common address books import (Google Contacts, macOS and iOS Contacts, Android, Thunderbird, Outlook).
- **FR-002**: A vCard card MUST contain the name, the phone in the international format, a nickname (the name in Viber, if it differs), the birthday (if known), the label "Viber" and a card identifier that stays the same for the account contact between runs.
- **FR-003**: viberdb MUST write the contacts to CSV with a header row and the columns `id` (the contact number in the database, `ContactID`: the same value as `id` in the `contacts` output and `contact_id` in the records of other commands), `name` (the name from the address book), `client_name` (the name in Viber), `phone`, `birthday` (`YYYY-MM-DD` or empty), `in_address_book` (`true`/`false`); the encoding and separators are such that LibreOffice Calc and Excel open the file with a double click without distorting Cyrillic text.
- **FR-004**: The format MUST be taken from the file extension (`.vcf`, `.csv`) or set explicitly. `-o -` (stdout) MUST give exit code 1: the export writes only to a file.
- **FR-005**: By default viberdb MUST export only the contacts from the owner's phone address book; all contacts known to Viber (including group members who are not in the address book) - only with `--all-known`.
- **FR-006**: The choice `--grep`, `--chat`, `--with-messages` MUST narrow the set of contacts (by default - the address book, with `--all-known` - all known contacts, FR-005); several conditions MUST work together (intersection). Group members who are not in the address book go into the `--chat` export only with `--all-known`.
- **FR-007**: With `--photos` viberdb MUST include in the vCard cards the contact photos found in the Viber profile; without `--photos` photos are not included.
- **FR-008**: The written file MUST be readable only by the owner; viberdb MUST refuse to write inside the Viber profile (also with `--force`); an existing vCard or CSV file MUST be replaced, any other existing file - only with `--force` (the common `--force` rule).
- **FR-009**: viberdb MUST print to stdout a summary in text, TSV and JSON Lines formats: `path` (the file), `format` (`vcard` or `csv`), `contacts` (written), `skipped_no_phone` (not written because there is no phone), `no_photo` (with `--photos`: photo not found), `bytes` (the file size; the common name in summaries, 005 FR-012); warnings go to stderr.
- **FR-010**: Names and other contact text MUST be written as data: without control characters and isolation marks, escaped by the rules of the format, so that a name cannot add fields or lines to the file.
- **FR-011**: The `contacts` output (text, TSV, JSON Lines) MUST contain the fields `client_name`, `birthday`, `in_address_book` together with the other contact fields.
- **FR-012**: The numbers of people who are not in the owner's address book (in the export with `--all-known`) MUST be written only with `--phones` (the common rule, 005 FR-019); without it such a contact has no phone (it does not go into vCard, it goes into CSV with an empty phone).
- **FR-013**: (removed 2026-12-23: there is no file output to stdout, the export writes only to a file)
- **FR-014**: The export MUST work with `--backup DIR`: contacts come from the backup history, photos (`--photos`) - from the backup avatars (002, FR-028).

### Key Entities

- **Contact**: an address book record of the Viber account: id, the name from the phone address book, the name the person set for themselves in Viber, phone, birthday, the "in address book" flag, the photo in the profile.
- **vCard card**: the form of a contact for import; a stable identifier links the cards of different exports.
- **CSV row**: the form of a contact for tables.
- **Choice**: the conditions by which contacts go into the export.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The vCard file is imported into Google Contacts, macOS Contacts, Android and Thunderbird without errors; the number of contacts, the names and the phones after import match the ones chosen in `contacts --format json`.
- **SC-002**: Two exports in a row without changes in the contacts give the same files; after a change of one contact only its card changes, and its identifier stays the same.
- **SC-003**: The CSV opens with a double click in LibreOffice Calc and Excel; Cyrillic text, commas, quotes and line breaks in names are not distorted in any cell.
- **SC-004**: The export of 5 000 contacts without photos finishes in 2 s on the owner's work machine.
- **SC-005**: On test data with names that contain line breaks, `:`, `;`, `,` and quotes, each contact gives exactly one vCard card and one CSV row.

## Assumptions

- The export is a mode of the existing `contacts` command with `-o FILE`; the final parameter names are set in the plan.
- The database has: the name from the phone address book (`Contact.Name`), the name in the Viber profile (`ClientName`), the phone (`Number`), the Viber identifier, the birthday (`DateOfBirth`), the address book flag (`ABContact`), the link to the downloaded photo (`DownloadID`). Checked on live profiles 2026-12-23 (Linux 27.x and 29.7, Windows 29.9.2): the contact photo is the file `<account>/Avatars/<Contact.DownloadID>` (JPEG without an extension); only a small part of the contacts have the files, Viber downloads them as they are shown (FR-007, `no_photo` in the summary); the birthday is stored in the form `YYYY-MM-DD` and is filled in for about 10% of contacts.
- The internal Viber identifier of the contact (MID) is not part of the export, neither in vCard nor in CSV: it is useless for import; `id` in CSV is the contact number in the database (FR-003).
- vCard version 3.0 in UTF-8: all the listed programs read it; the name is not split into last name and first name (this cannot be guessed from the address book name), it goes as a whole into the display name.
- CSV has its own columns, not the Google or Outlook template: vCard is the format for import into address books. The encoding is UTF-8 with a byte order mark, the separator is a comma, quotes follow RFC 4180.
- The export is a file that the owner asked for explicitly (principle II); it contains the phones of third parties, so only the owner has access; an agent exports contacts only at the owner's request.
- The data source is the decrypted copy from the cache (specification 001).
- Contact groups, addresses, email and other fields that are not in the Viber database are not exported.
