## 1. Model and discovery

- [x] 1.1 `core`: `mcp.toml` model (read, set one switch keeping comments and unknown names). Verify: unit tests
- [x] 1.2 `cerboid`: `discover(kind, host)` for Claude user/plugin and OpenCode, cerbo-like names dropped. Verify: unit tests with fixture homes

## 2. Sessions

- [x] 2.1 Claude: `deniedMcpServers` for the servers that are off (bare or `plugin:<plugin>:<server>`), off user-scope servers left out of `.claude.json`; OpenCode config with only the ones on. Verify: unit tests; `real_agents` smoke shows an on plugin server started and an off user server not
- [x] 2.2 Tauri commands `vault_agent_mcp_list` / `vault_agent_mcp_set` (the app reads the host setup itself, as for host paths). Verify: `cargo test -p cerbo-desktop` (and `cargo check`)

## 3. UI

- [x] 3.1 "MCP servers" in the agent settings with switches. Verify: `bun run check`
- [x] 3.2 e2e on the desktop and a phone: list, switch on, `mcp.toml` written. Verify: the spec passes
