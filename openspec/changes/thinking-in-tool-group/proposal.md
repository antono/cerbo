# Proposal: Thinking joins the tool group

## Why

An agent often thinks between two tool calls. Each thought is drawn as its
own "Thinking" block and ends the group of tool calls before it, so one run
of work falls apart into many one-call groups and the chat is long again
(reported on 2026-12-30).

## What Changes

- A thought is a step of the group, like a tool call: thoughts and tool calls
  that follow each other are one line.
- In the opened group a thought is one row (brain icon, "Thinking", its first
  line) that opens to its text, in the same accordion as the calls.
- The group's line still counts tool calls only. While the agent thinks it
  shows the spinner and "Thinking"; a group of thoughts alone reads
  "Thinking".

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `agent-tool-calls`: a thought no longer ends a group; it is a row in it.

## Non-goals

- Grouping across a message, an approval, a changed-object link or a notice.
- Changing what the daemon records or what a tool row shows.

## Impact

- `src/lib/agent/feed.ts`, `AgentFeed.svelte`, `ToolGroup.svelte`,
  `ToolRow.svelte`, new `StepRow.svelte` and `ThoughtRow.svelte`,
  `AgentPanel.svelte` (passes whether a turn runs).
- Unit tests of the feed and e2e `agent-panel`, on desktop and phone.
