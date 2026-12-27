# Tasks: Group members

**Input**: [spec.md](./spec.md), [plan.md](./plan.md)

- [x] T001 plan.md, tasks.md
- [x] T002 `members CHAT`: rows, roles, counts, order, `--role`, `--all` (FR-001 - FR-008, FR-010, FR-014)
- [x] T003 `--history`: the service messages of membership and the journal of a backup copy (FR-009, FR-013, FR-015)
- [x] T004 `chats --member CONTACT` (FR-006); an MCP tool
- [x] T005 tests; docs (en, ru), `llms.txt`, `llms.ru.txt`, `AGENTS.md`, `changes.md`
- [x] T006 live in a test group of the VM: add, remove and leave, then `members --history` (the codes 67 and 65
  have low confidence)
  Done 2026-12-27 (VM 29.9.2 creates the group with the laptop account, removes it, adds it again, the laptop
  leaves): `members --history` prints `removed` (69, by the admin), `joined` (66, by the admin), `left` (77,
  by the member); `members` shows the admin alone after that. The first member of a new group gets no
  service message on the side of the creator. 67 (several members at once) and 65 stay unchecked: the
  test rig has one other account.
