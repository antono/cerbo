# Proposal: Tool calls folded into one line

## Why

An agent turn can make dozens of tool calls. Each is drawn as its own framed
row, so the chat fills with tool rows and the answer is hard to find
(reported on 2026-12-20).

## What Changes

- Tool calls that follow each other in the chat are one group, drawn as a
  single line: a "brain with running signals" spinner while a call runs (a
  check or a cross once all are done), what runs now or how many calls were
  made, and how many failed.
- A tap on the line opens a dense list of the calls, one line each, without
  gaps or frames between them.
- Each call opens to its details as before (tool, call id, input, output),
  accordion style: opening one closes the others in its group.

## Capabilities

### New Capabilities

- `agent-tool-calls`: how the agent panel shows an agent's tool calls.

### Modified Capabilities

None.

## Non-goals

- Changing what a tool row shows when open.
- Grouping across a message, a thought or an approval card: those end a
  group.
- Hiding tool calls entirely.

## Impact

- `src/lib/agent/feed.ts` (grouping, summary), new `ToolGroup.svelte` and
  `BrainSpinner.svelte`, `ToolRow.svelte` (open state from its group),
  `AgentFeed.svelte`.
- e2e `agent-panel`, `agilo-agent` open the group before reading rows.
