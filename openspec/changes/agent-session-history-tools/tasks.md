## 1. Daemon

- [x] 1.1 `cerboid/src/server.rs`: allow agent connections `SessionList` with their bound vault and `SessionEvents` for sessions of that vault; keep all other session calls and foreign/unknown sessions refused
- [x] 1.2 Integration test in `cerboid/tests/sessions.rs`: an agent connection can list and read its vault's sessions, cannot list all vaults or read another vault's session, and other session calls stay forbidden

## 2. MCP tools and docs

- [x] 2.1 `cerboid/src/mcp/mod.rs`: add `session_list` and `session_read` (`session`, `after_seq`, `limit`) as read-only tools at every permission level
- [x] 2.2 `cli/tests/daemon_mcp.rs`: update the read tool list and test listing and reading a session's history through the MCP server, including paging and a foreign session refused
- [x] 2.3 Update `cerboid/src/mcp/guide/usage.md`, regenerate `.agents/skills/cerbo-mcp-usage/SKILL.md`, and add the tools to `cli/man/cerbo.md`

## 3. Checks

- [x] 3.1 Targeted cargo tests (daemon_mcp, sessions, daemon, mcp guide)
