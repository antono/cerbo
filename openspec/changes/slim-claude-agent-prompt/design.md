# Design: A lean prompt for the Claude agent

## Context

Measured from the failing session's log (`deferred_tools_delta.surfacedDefinitions`,
`api-request-shape.tools`): connectors ~188k tokens, own MCP tools ~60k,
built-ins ~2k, system ~1.5k.

## Decisions

- **D1 `ToolSearch` allowed.** It only reads tool definitions; it changes no
  file and runs nothing, so the sandbox's guarantees stand. Also in the
  settings' `allow`, so it never asks.
- **D2 Connectors off, two ways.** The setting `disableClaudeAiConnectors`
  and the variable `ENABLE_CLAUDEAI_MCP_SERVERS=false` (both named by the
  Claude Code binary 2.x shipped with claude-agent-acp 0.117.1: "disableClaudeAiConnectors
  setting or ENABLE_CLAUDEAI_MCP_SERVERS env var"). Connectors reach the
  person's mail, HR and company data; a vault agent should not have them
  without being asked, and the person chose to turn them off.

## Risks / Trade-offs

- A later Claude Code may rename the switch: the unit test pins both, and the
  context pill will show the cost if it comes back.
