# Proposal: The agent's MCP servers, switched on and off in the vault

## Why

The agent gets every MCP server of the person's own setup, whether the vault
needs it or not: on 2026-12-20 the Claude agent carried ~60k tokens of
`mcphub` tools (gimp, blender, freecad, a second cerbo, ...) in each request.
The person wants each server optional, with the switches kept in the vault
(reported on 2026-12-20, file chosen: a separate `mcp.toml`).

## What Changes

- The daemon reads the person's MCP servers itself: Claude Code's user-scope
  `mcpServers`, the `.mcp.json` of the personal plugins in `~/.claude/skills`,
  and OpenCode's `mcp` table.
- A vault file `mcp.toml` at the vault root holds an on/off switch per
  server name. A server not in it is off.
- A session gets only the switched-on servers, besides `cerbo`: Claude's
  settings deny every server that is off; OpenCode's config gets only the
  ones that are on.
- Agent settings list the servers found on this host, each with a switch.

## Capabilities

### New Capabilities

- `agent-mcp-switches`: which of the person's MCP servers an agent session
  gets, and where the choice is kept.

### Modified Capabilities

None (the host-share rules live in the unarchived change of the sandbox).

## Non-goals

- Agilo: it has no MCP client for HTTP and no own servers; it keeps `cerbo` only.
- Switching single tools inside a server (an `mcphub` backend is one server).
- Defining servers in the vault: commands and URLs stay on each host.
- claude.ai connectors (off since `slim-claude-agent-prompt`).

## Impact

- `cerboid`: discovery, the agent home's settings and `.claude.json`, the
  OpenCode config, `mcp.toml` read and write, an RPC to list and switch
  servers.
- `core`: the `mcp.toml` model.
- UI: a section in the agent settings, desktop and phone e2e.
