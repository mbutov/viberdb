# Tasks: The skill, the MCP server and the npm package in the catalogs of agents

## Phase 1: npm (US2, FR-003, FR-007, part of FR-008)

- [x] T001 `npm/viberdb`: the launcher (plain JS, no dependencies, no install script), the optional
  dependencies `@viberdb/<os>-<cpu>`, README
- [x] T002 `npm/platform.mjs`: the package of one platform from a release binary
- [x] T003 `release.yml`: the job `npm` (trusted publishing, the platform packages first, versions
  checked against the tag)
- [x] T004 `npm/check.mjs` in CI on Linux, macOS, Windows: packed, installed, `npx viberdb --version`,
  `upgrade` defers to npm
- [x] T005 `setup::from_npm` (`VIBERDB_NPM`, `node_modules`): `upgrade` refuses, the notice names npm
- [x] T006 `tests/release.rs`: the npm package has the version of the crate
- [x] T007 Docs en/ru (installation), `llms.txt`, `llms.ru.txt`, `changes.md`, `AGENTS.md`
- [x] T008 Live: the first release publishes the four packages; `npx viberdb@0.8.0 --version` on
  Linux, macOS, Windows
  Done 2026-12-24: the release job published `viberdb`, `@viberdb/linux-x64`, `darwin-arm64`,
  `win32-x64` 0.8.0 with provenance; `npx viberdb@0.8.0 --version` gave 0.8.0 on the work computer
  (Linux), the Mac mini and the Windows VM.

## Phase 2: the catalogs (US1, US3, FR-001, FR-002, FR-004-FR-006, FR-009)

- [x] T009 `skills/viberdb/SKILL.md` (bundled into the binary), `install --skill`, `install --mcp AGENT`,
  `uninstall` removes them, `upgrade` refreshes the skill
- [x] T010 `server.json` and `mcp-publisher login github-oidc` in `release.yml`
- [x] T011 `.claude-plugin/marketplace.json`, `plugin.json`, `gemini-extension.json`, `context7.json`
- [x] T012 `viberdb.mcpb` in the release
- [x] T013 The version check of all of them in `tests/release.rs` and `release.yml`; README badges
- [x] T014 Context7: the library is claimed (GitHub account, 2026-12-21), `context7.json` with the rules of npm and the skill
- [ ] T015 Live: the plugin from the marketplace, `npx skills add`, the extension of Gemini CLI,
  `viberdb.mcpb` in Claude Desktop, the server in the MCP Registry after the release
