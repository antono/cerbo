## Why

Several agents (OpenCode, Claude Code, Agilo) can work on the same vault, and
the daemon keeps each session's stored history. An agent cannot see what the
other agents did or discussed in their sessions of that vault, so it repeats
work or misses decisions already made.

## What Changes

- The MCP server offers two read-only tools, `session_list` and
  `session_read`, at every permission level.
- `session_list` lists the stored sessions of the current vault, newest first,
  with their id, agent, title, state and times.
- `session_read` returns the stored feed events of one session of the current
  vault: messages, tool calls, page changes and outcomes, paged with
  `after_seq` and `limit`.
- An agent connection may call those two daemon calls only for its bound
  vault; a session of another vault or an unknown session is refused, and
  every other session operation stays forbidden to agent connections.
- The guides, skill files and man page describe the tools.

## Capabilities

### New Capabilities

- `agent-session-history`: reading the stored session histories of one vault
  from an agent's MCP tools.

### Modified Capabilities

None.

## Non-goals

- Creating, sending to, ending, resuming or deleting sessions from a tool.
- Reading sessions of another vault, or watching a session live.
- A UI change: the agent panel already uses the daemon's session calls.

## Impact

- `cerboid/src/server.rs`: `agent_refusal` allows `SessionList` with the bound
  vault and `SessionEvents` for a session of the bound vault.
- `cerboid/src/mcp/mod.rs`: the two tools and their parameters.
- `cerboid/src/mcp/guide/usage.md`, its skill file, and `cli/man/cerbo.md`.
- `cli/tests/daemon_mcp.rs`, `cerboid/tests/sessions.rs`: tools and access
  boundaries.
