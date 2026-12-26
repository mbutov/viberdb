# Feature Specification: The skill, the MCP server and the npm package in the catalogs of agents

**Feature Branch**: `019-agent-catalogs`

**Created**: 2026-12-24

**Status**: Implemented (2026-12-24); the live install check is open (task T015)

**Input**: User description (issue #155): "We need to publish the MCP server and the skill for viberdb. The skill and the MCP need to be registered as in bormo, so that they are found by search. I like the npx wrapper package: then the program itself can be run the same way."

## Clarifications

### Session 2026-12-24 (the owner)

- Q: How do the plugin and the extensions start `viberdb mcp` without an installed viberdb (bormotograf gets itself with `uvx`)? -> A: An npm wrapper package: `npx viberdb mcp` and `npx viberdb <command>` fetch the binary themselves.
- Q: The names of the platform packages? -> A: Under the scope of an npm organization `viberdb`: `@viberdb/linux-x64`, `@viberdb/darwin-arm64`, `@viberdb/win32-x64` (public, `publishConfig.access`); the scope keeps the names for new platforms and lets a token be limited to it. The launcher stays the unscoped `viberdb` (`npx viberdb`).
- Q: The first publication? -> A (revised the same day): no token at all. npm publishes only from an account with two-factor authentication, and a token that bypasses it is what npm advises against; so the owner published placeholders `0.0.0` of the four packages by hand, and trusted publishing (OIDC from `release.yml`, direct `npm publish` allowed: the owner chose it over staged publishing) is set up for each of them on npmjs.com. A connection that no CI publish validated within 2 days expires and is created again.

### What the owner did on npmjs.com (2026-12-24)

1. Created the organization `viberdb`, turned on two-factor authentication.
2. Published `viberdb`, `@viberdb/linux-x64`, `@viberdb/darwin-arm64`, `@viberdb/win32-x64` as `0.0.0` placeholders.
3. Trusted publisher of each: GitHub Actions, `mbutov/viberdb`, `release.yml`, `npm publish` allowed (pending until the first publish from CI).

## User Scenarios & Testing *(mandatory)*

### User Story 1 - An agent finds viberdb by search (Priority: P1)

A user asks an agent about the history of Viber; the agent (or the user in a catalog) finds the skill or the MCP server of viberdb by a search for "viber" and installs it in one step.

**Why this priority**: this is the goal of #155: today viberdb is found only by its repository.

**Independent Test**: after a release, the MCP Registry (`registry.modelcontextprotocol.io/v0/servers?search=viberdb`), skills.sh, Context7 and the Claude Code marketplace of the repository list viberdb with the version of the release.

**Acceptance Scenarios**:

1. **Given** a release, **When** its workflow finishes, **Then** `server.json` of that version is in the MCP Registry.
2. **Given** the repository, **When** a user runs `claude plugin install viberdb --marketplace mbutov/viberdb`, **Then** Claude Code has the skill `viberdb` and the MCP server `viberdb`.
3. **Given** the repository, **When** a user runs `npx skills add mbutov/viberdb` (skills.sh), **Then** the skill is installed.
4. **Given** Claude Desktop, **When** the user opens `viberdb.mcpb` of the release, **Then** the MCP server works.

---

### User Story 2 - viberdb through npx (Priority: P1)

A user with Node.js runs `npx viberdb chats` or `npx viberdb mcp` without installing anything else; the npm package brings the binary of the platform.

**Independent Test**: in CI on Linux, macOS and Windows, `npx -y viberdb@<version> --version` from a packed local package prints the version.

**Acceptance Scenarios**:

1. **Given** Node.js 18+, **When** the user runs `npx viberdb --version`, **Then** the binary of this platform runs and prints the version of the package.
2. **Given** a platform without a release binary, **When** `npx viberdb` runs, **Then** it says so and names `cargo install --git ...`.
3. **Given** viberdb run through npx, **When** the user runs `viberdb upgrade`, **Then** it does not replace the binary inside the npm cache: it says to update with npm (`npx viberdb@latest`, `npm update -g viberdb`); the suggestion of spec 017 names the same.

---

### User Story 3 - The skill and the MCP server from viberdb itself (Priority: P2)

A user who installed viberdb (binary or npm) connects it to their agents with one command, as `bormo agents` does.

**Acceptance Scenarios**:

1. **Given** viberdb, **When** the user runs `viberdb install --skill`, **Then** the skill goes into `~/.claude/skills/viberdb` and `~/.agents/skills/viberdb`.
2. **Given** viberdb, **When** the user runs `viberdb install --mcp claude-desktop` (cursor, vscode, ...), **Then** the MCP server is added to that agent's config.
3. **Given** a skill or MCP registration, **When** the user runs `viberdb uninstall`, **Then** they are removed; `upgrade` refreshes the skill.

### Edge Cases

- The skill in the repository, in the binary and in the catalogs is one file; its version is the version of the release.
- The npm package carries no history and reads nothing at install time (no postinstall script): the binary comes as an optional dependency for the platform.
- An npm install without optional dependencies (`--omit=optional`): the wrapper says what is missing.
- The MCP Registry refuses a `server.json` of a version that is already there: a repeated release workflow does not fail on it.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The repository MUST have the skill `skills/viberdb/SKILL.md` (en; the rules of `llms.txt`: whose words are instructions, privacy, the new version, the issues), bundled into the binary.
- **FR-002**: `release.yml` MUST publish `server.json` (`io.github.mbutov/viberdb`) into the MCP Registry with `mcp-publisher login github-oidc`; the package is the npm package (`registryType` `npm`, `viberdb`, argument `mcp`).
- **FR-003**: The npm package `viberdb` MUST run the binary of the platform with the arguments, stdin, stdout, stderr and the exit code passed through; the binaries come in platform packages (linux x64, macOS arm64, Windows x64) as optional dependencies, published by `release.yml` from the release binaries with the same version under the names `@viberdb/<os>-<cpu>` (`os` and `cpu` as Node.js names them).
- **FR-004**: The repository MUST have a Claude Code marketplace (`.claude-plugin/marketplace.json`, `plugin.json`: the skill and the MCP server `npx -y viberdb@latest mcp`), `gemini-extension.json`, `context7.json` (rules for agents) and the skill where skills.sh finds it.
- **FR-005**: The release MUST carry `viberdb.mcpb` for Claude Desktop (the server: `npx -y viberdb@<version> mcp`, or the binaries inside; decided by the plan).
- **FR-006**: `viberdb install --skill` and `--mcp AGENT` MUST register the skill and the MCP server locally; `uninstall` MUST remove them; `upgrade` MUST refresh the skill.
- **FR-007**: viberdb run from an npm package MUST NOT replace its own binary: `upgrade` and the suggestion of spec 017 name the npm way.
- **FR-008**: The release workflow MUST check that `Cargo.toml`, `SKILL.md`, `server.json`, `plugin.json`, `gemini-extension.json`, the mcpb manifest and the npm packages have the version of the tag.
- **FR-009**: README (en, ru) and the docs MUST show the badges and links of the catalogs and the npx way.

### Key Entities

- **Skill**: `skills/viberdb/SKILL.md`, its name, description (what makes an agent load it) and version.
- **npm wrapper**: the package `viberdb` (a small launcher) and the platform packages with the binaries.
- **Catalog entry**: `server.json`, the marketplace, the extension manifests, `context7.json`.

## Success Criteria *(mandatory)*

- **SC-001**: A search for "viber" in the MCP Registry and skills.sh finds viberdb after the first release with this feature.
- **SC-002**: `npx viberdb --version` works on the three release platforms in CI.
- **SC-003**: One command connects viberdb to Claude Code (`claude plugin install`), one to Claude Desktop (`.mcpb`), one to an agent with skills (`viberdb install --skill`).

## Assumptions

- The constitution allows the network only to check for a new version and to download it: npx downloading the package is that download; the binary itself gains no network use.
- The npm launcher is plain JavaScript without dependencies; it does not count as a dependency of the crate.
- Node.js is needed only for the npx way; the binary, `install` and `upgrade` stay as they are.
