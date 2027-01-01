# Proposal: Changed objects join the tool group

## Why

When the agent changes an object, the feed draws a "Changed: ..." button of
its own. It ends the group of tool calls around it, so a turn with a few edits
falls apart into many small groups, as thoughts did before
`thinking-in-tool-group`.

## What Changes

- A changed object is a step of the group, like a tool call and a thought: a
  row with an icon, "Changed" and the object's title.
- Tapping the row does what the button did: it opens the agent's changes as a
  diff, or the object when there are no texts.
- The group's line says how many objects changed: "3 tool calls · 1 changed".
- A change with no step next to it is one row in the same frame, still one tap
  away from its diff.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `agent-tool-calls`: a changed object no longer ends a group; it is a row in it.

## Non-goals

- Messages, approval cards and notices still end a group.
- Changing what the diff shows, or when the daemon reports a change.

## Impact

- `src/lib/agent/feed.ts`, `AgentFeed.svelte`, `ToolGroup.svelte`,
  `StepRow.svelte`, new `ChangeRow.svelte`.
- Unit tests of the feed and e2e `agent-panel`, on desktop and phone.
