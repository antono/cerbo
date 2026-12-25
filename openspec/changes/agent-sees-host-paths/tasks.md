## 1. Daemon

- [x] 1.1 `cerboid/src/sessions/mod.rs`: `told_host` per live session; read `agent::get_host` on send; add the hidden note only when the effective setting changed and was or is on; combine with the open note before the person's text; unit tests for first, same, changed path/mode, turned off, off from start

## 2. Agents and docs

- [x] 2.1 Integration test in `cerboid/tests/sessions.rs` with the fake agent: no note while host access off, note after enabling/paths change, no note when unchanged, note when turned off
- [x] 2.2 Integration test in `cerboid/tests/agilo.rs` with the mock API: Agilo's prompt gets the note and follows changes
- [x] 2.3 Update `cerboid/src/mcp/guide/management.md` and `.agents/skills/cerbo-mcp-management/SKILL.md` (and the man page if it describes host access) to say the agent is told the shared paths

## 3. Checks

- [x] 3.1 Targeted cargo tests (sessions, agilo, mcp guide, host_access)
