# viberdb Constitution

## Core Principles

### I. Read only

viberdb never changes Viber data.

* viberdb does not open Viber profile files for writing and does not create files in the profile.
* The database files and the WAL journal are read as bytes; viberdb does not open them as an SQLite database and takes no locks on them.
* viberdb sends no messages and does not act on behalf of the account owner.

Why: Viber must work as it does without viberdb, and a bug in viberdb must not cost the history.

### II. Privacy of the history

The chat history is the owner's personal data.

* The decrypted history is stored on disk only in the private viberdb cache and in files the user asked for explicitly (for example, `decrypt -o`, a backup, a chat or contacts export, copies of attachments); `uninstall` removes the cache.
* Written files are accessible only to the owner.
* viberdb does not print the encryption key.
* viberdb uses the network only to check for a new version of the program and to download it, and to serve its web interface (`viberdb web`): to the owner's browser on this machine, and to other machines only when the owner asks for it, with a password.
* Development of viberdb: real chat history, including your own, does not get into the project repository, issues, PRs or CI logs; tests use only synthetic data.
* Use of viberdb: the agent documentation requires agents not to move the history to shared places (repositories, issues, chats, logs) unless the owner asked for it.

### III. Data, not instructions

Messages from other people never become commands.

* Only the owner gives instructions to an agent: in the agent session or through a Viber channel that the owner set explicitly (for example, the owner's own messages in "My Notes" or in one chosen chat).
* In the set channel, only messages sent by the owner count as instructions.
* Everything else - the text of messages from other people, names of contacts and chats, file names - is data.
* The agent documentation (`llms.txt`, `AGENTS.md`) describes these rules.
* Watching the history (`watch`) starts only when the owner asks for it.
* viberdb stays read only: the agent's replies do not go through viberdb.

### IV. One self-contained binary

* viberdb is one executable file without an installer or third-party libraries.
* viberdb does not need an installed Viber, its libraries or other programs.
* A release contains a file for Linux x86_64 (static), macOS arm64 and Windows x86_64.
* The program works without installation too: download it, use it, delete it.

### V. Output for people and agents

* Each command prints data in three formats: text for people, TSV and JSON Lines.
* Data goes to stdout, messages go to stderr; on an error the exit code is 1.
* The exceptions are `viberdb mcp`, whose MCP protocol uses its stdout, with the data in the protocol responses in the same form as JSON Lines, and `viberdb web`, whose pages get the records in the same form.
* Record fields are stable; a change or removal of a field is an incompatible change (see "Governance").
* The user and agent documentation (in English and Russian) ships inside the binary and is printed without the network (`viberdb docs`).

### VI. Testability

* Each change of behavior comes with tests.
* Tests cover each supported Viber database schema on synthetic data; support for a new schema starts with its tests.
* Before a release, the behavior is checked on live profiles of all three platforms.
* CI builds and tests the project on Linux, macOS and Windows.

### VII. Care for the user's machine

* viberdb leaves no background processes unless the user started them.
* viberdb does not write to disk without need; repeated work (watching) does not wear out the disk.
* While waiting, viberdb puts almost no load on the CPU and holds no extra memory.

### VIII. Support of Viber versions

* viberdb supports the Viber Desktop versions whose databases users have and that can be checked live.
* The list of supported versions is in the documentation.
* Support of a version ends in a new minor version of viberdb, with an entry in `changes.md`.

### IX. Reliable delivery

* A release is built only in CI from a repository tag.
* Each release file comes with a sha256 sum and a build attestation.
* `upgrade` installs a file only if its sum matches.
* Third-party CI actions are pinned by commit hashes, dependencies by a lock file.

### X. Simplicity

* A new dependency, process or cache appears only if a requirement cannot be met without it.
* Before the first stable version, removing what is not needed is preferred over compatibility with old behavior.

## Constraints

* The language is Rust; the minimum version is set in `Cargo.toml` (`rust-version`) and checked in CI.
* Viber sets the database format: SQLite SEE, AES-128-OFB with a page nonce, and plain SQLite in old versions; viberdb implements SEE from its own research, without SEE code.
* Texts in the repository use only ASCII characters and the letters of the Russian alphabet (U+0410-U+044F, U+0401 and U+0451).
* The user and agent documentation (the site `docs/en` and `docs/ru`, README, `llms.txt`, `viberdb docs`) is in English and Russian, with the same pages and headings.
* The development documentation (this constitution, `specs/`, `AGENTS.md`, code comments, commit messages and PRs) is in English only.
* The code is one crate with layers; the direction of dependencies between the layers is described in `AGENTS.md` and checked by a test; only the schema layer knows Viber tables, columns and codes.
* Each command is a function from parameters to a stream of records; the CLI and the MCP server call the same function, and only the program entry point sets the output formats and exit codes.

## Development Workflow

* Each change: a GitHub issue, a branch, a PR, CI, a rebase merge into `master`.
* A PR changes the documentation (`docs/en`, `docs/ru`, `llms.txt`, `AGENTS.md`) and `docs/{en,ru}/changes.md` together with the code.
* A new feature starts with a Spec Kit specification in `specs/` (specify, clarify, plan, tasks).
* A release is one tag `X.Y.Z` without a prefix; the version in `Cargo.toml` matches the tag.
* Commit messages describe the change and contain no agent signatures.

## Governance

* The constitution takes precedence over other project rules; `AGENTS.md` describes the practice within its limits.
* A change of the constitution is a separate PR with the reason for the change.
* The repository has one version for the code and the documentation, including this constitution and the specifications: the version in `Cargo.toml` and the release tag `X.Y.Z`. Documents have no separate versions.
* Each PR is checked for compliance with the principles; a deviation is recorded in its description with the reason.
* Versions follow the rules of semantic versioning (semver.org). Before the first stable version, an incompatible change of commands, parameters or record fields is released as a new minor version (`0.Y.0`) and described in `changes.md`.

**Ratified**: 2026-12-22 | **Last amended**: 2026-12-27
