## 1. Feed

- [x] 1.1 `groupFeed` puts thoughts into the group, `toolGroupSummary` counts calls only and knows "thinking now", `thoughtPreview`. Verify: vitest for thoughts between, before and after calls, a group of thoughts alone, the running text
- [x] 1.2 `StepRow.svelte` as the shared row, `ToolRow` on it, new `ThoughtRow.svelte`, `ToolGroup` with one open step, `AgentFeed` without its own thought block. Verify: `bun run check` has no errors

## 2. Tests

- [x] 2.1 e2e `agent-panel`: calls with thoughts between them are one line, the opened list shows them in order, a thought opens to its text; on desktop and on a phone. Verify: the spec passes
