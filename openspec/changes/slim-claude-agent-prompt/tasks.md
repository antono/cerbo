## 1. Daemon

- [x] 1.1 `ToolSearch` in `CLAUDE_ALLOWED_TOOLS` and the settings' `allow`; `disableClaudeAiConnectors` in `claude_settings`; `ENABLE_CLAUDEAI_MCP_SERVERS=false` in `agent_env`. Verify: `cargo test -p cerboid sandbox`

## 2. Check

- [ ] 2.1 A real Claude session's log shows `toolSearchAbsent` false and no claude.ai tools. Verify: the request size in the log
