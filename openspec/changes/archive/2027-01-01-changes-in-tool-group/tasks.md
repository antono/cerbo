## 1. Feed

- [x] 1.1 `groupFeed` puts changed objects into the group and `toolGroupSummary` counts them. Verify: vitest for changes between calls, a change alone, several changes without calls, the running text
- [x] 1.2 `StepRow` with a `link` form, new `ChangeRow.svelte`, `ToolGroup` draws it and a lone change as one row, `AgentFeed` without its own button. Verify: `bun run check` has no errors

## 2. Tests

- [x] 2.1 e2e `agent-panel`: a change stays in the group of its call, the line counts it, its row opens the diff; after an approval it is a row of its own; on desktop and on a phone. Verify: the spec passes
