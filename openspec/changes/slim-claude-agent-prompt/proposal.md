# Proposal: A lean prompt for the Claude agent

## Why

On 2026-12-20 a one-line request to the Claude agent failed with "Prompt is
too long: ~271070 tokens (limit 200000)", with ~3k tokens of conversation.
Its session log shows ~188k tokens of claude.ai connector tools (Fibery,
BambooHR, Gmail, Moss, Google, ...) inlined in full, and ~60k of the user's
own MCP tools. Claude Code defers big tool sets behind its `ToolSearch` tool,
but the daemon starts the agent with only `Bash`, `WebFetch` and
`WebSearch`, so the log says `toolSearchAbsent: true` and every definition is
sent in every request.

## What Changes

- The agent also gets `ToolSearch`, a read-only tool that loads a tool's
  definition when it is needed.
- claude.ai connectors are not loaded for the agent: `disableClaudeAiConnectors`
  in the agent home's settings and `ENABLE_CLAUDEAI_MCP_SERVERS=false` in its
  environment.

## Capabilities

### New Capabilities

- `claude-agent-tools`: which tools the Claude agent started by the daemon
  has, and what it does not load.

### Modified Capabilities

None.

## Non-goals

- Filtering the user's own MCP servers or plugins (they stay, deferred).
- The context-use pill (a separate change).

## Impact

- `cerboid/src/sandbox.rs`: `CLAUDE_ALLOWED_TOOLS`, `claude_settings`,
  `agent_env`; their unit tests.
