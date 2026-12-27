# Proposal: A pill with the agent's context use

## Why

On 2026-12-20 a request failed with "Prompt is too long" and nothing in the
panel showed how full the context window was or what filled it. The person
asked for a small pill with the window's use that opens to what takes how
many tokens.

## What Changes

- The daemon keeps the agent's ACP `usage_update` (tokens in the window, the
  window's size, cost) as a session event.
- A pill in the agent panel's header shows the use of the active session's
  window ("37%" or "74k" when the size is unknown), coloured as it fills.
- A tap opens a summary: a ring gauge and a proportional bar of the window,
  used / size, the tokens spent in the session, the cost when the agent tells
  it, and a coloured ledger of the parts the agent reports with their tokens.
- Agilo reports its usage after each answer: the API's token counts, the
  model's window from the model list, the tokens spent in the session, and
  estimated parts (system prompt, tool definitions, conversation).

## Capabilities

### New Capabilities

- `agent-context-pill`: how the panel shows a session's context use.

### Modified Capabilities

None.

## Non-goals

- A breakdown for Claude Code or OpenCode: ACP carries only their totals.
- Compacting from the pill (Agilo's compaction is part of its identity change).

## Impact

- `core::rpc` (event `Usage`), `cerboid` (map `usage_update`), Agilo
  (`stream_options.include_usage`, model `context_length`), the fake agent
  (`usage` step), the panel (pill, popover), e2e desktop and phone.
