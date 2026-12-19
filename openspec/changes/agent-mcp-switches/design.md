# Design: The agent's MCP servers, switched on and off in the vault

## Context

Before this change (`cerboid/src/sandbox.rs`): `host_shares` copies Claude's user-scope
`mcpServers` into the agent home's `.claude.json` and binds
`~/.claude/skills` (personal plugins, each with its `.mcp.json`), with
`strictMcpConfig: false`; OpenCode gets its `mcp` table in
`OPENCODE_CONFIG_CONTENT`. `session/new` carries only stdio servers
(`acp::McpServer`).

The person's `mcphub` (in the home-manager plugin) is an HTTP server whose
headers come from a `headersHelper` command run at connect time.

## Decisions

- **D1 The daemon owns the list.** `discover(kind, host)` gives
  `[{name, source, transport}]`: Claude from user `mcpServers` (source
  `user`) and each plugin's `.mcp.json` (source `plugin <dir>`); OpenCode from
  its `mcp` table. Names that look like `cerbo` are dropped, as today.
  Duplicate names: the user scope wins over a plugin.
- **D2 Claude Code still loads them; the daemon denies the ones that are
  off.** The agent home's user settings get `deniedMcpServers` with one entry
  per switched-off server: the bare name for a user-scope server, and
  `plugin:<plugin>:<server>` for a plugin's, where `<plugin>` is the `name`
  in its `.claude-plugin/plugin.json`. User-scope servers that are off are also
  left out of the agent home's `.claude.json`. Checked with the real adapter
  (`real_agents` smoke, 2026-12-20): both forms stop the server, and the
  session's `cerbo` still connects. Rejected:
  - `strictMcpConfig: true` with the servers passed in `session/new`: ACP
    carries only fixed headers, and `mcphub` gets its key from a
    `headersHelper` command at each connect;
  - `allowedMcpServers`: it blocked a plugin's server under every name tried.
  A deny list fails open for a server the daemon does not see, but the daemon
  reads the very files the agent gets (the user-scope `.claude.json` it writes
  and the plugin directory it binds), so nothing else reaches the agent.
- **D3 OpenCode** gets only the switched-on entries of its `mcp` table in
  `OPENCODE_CONFIG_CONTENT`.
- **D4 `mcp.toml`** at the vault root (flat layout), read on each session
  start, rewritten whole on each switch with a fixed header (the person does
  not edit it by hand; a file that does not parse is never overwritten):

  ```toml
  # Which of this host's MCP servers the vault's agents get.
  [servers.mcphub]
  enabled = true
  ```

  Keyed by name, not per agent: the same name is the same server to the
  person. Unknown names are kept.
- **D5 Default off.** A server not named is off: a vault opened on a new host
  does not hand that host's servers to its agent unasked, and the prompt stays
  small.
- **D6 UI.** Agent settings, below "Allowed paths": "MCP servers", a row per
  server: name, source in words ("Claude plugin hm", "Claude user",
  "OpenCode"), transport, the shadcn `Switch`. Empty state: "No MCP servers
  in this host's setup". Tauri commands `vault_agent_mcp_list(vault, agent)` /
  `vault_agent_mcp_set(vault, name, enabled)`, calling `core::agent_mcp`
  with the app's own environment, as the host-path commands do.

## Risks / Trade-offs

- A switch applies to new sessions only; the row says so in its hint.
- Turning a server on hands the agent its tools without a further question;
  the tools still pass the vault's permission mode on each call.
