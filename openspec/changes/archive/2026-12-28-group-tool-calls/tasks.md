## 1. Feed

- [x] 1.1 `groupFeed` and `toolGroupSummary` in `feed.ts`. Verify: vitest for runs, breaks by other items, keys, running label, counts and failures
- [x] 1.2 `BrainSpinner.svelte` (reduced motion without motion), `ToolGroup.svelte` (closed line, dense list, accordion), `ToolRow` open state from its group, `AgentFeed` draws groups. Verify: `bun run check` has no errors

## 2. Tests

- [x] 2.1 e2e `agent-panel` and `agilo-agent` open the group first; new e2e checks the closed line, opening, the accordion, and a phone run with the line and rows on screen. Verify: the specs pass

## 3. Fixes after use

- [x] 3.1 Feed items do not shrink in the scrolling feed (an opened group was squeezed in a long chat); e2e on desktop and phone
- [x] 3.2 A finished call keeps its status when reported running again (`keptStatus`); unit tests
