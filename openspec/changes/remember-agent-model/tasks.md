# Tasks

## 1. Remember the choice

- [x] 1.1 In `src/lib/agent/store.svelte.ts`, `setSessionOption` first calls `session_option_set`, then reads `agent_options` and calls `agent_defaults_set` with the stored defaults plus the changed `model` or `effort`; any other option kind only changes the session. Verify: the unit test in 2.1 passes.
- [x] 1.2 Keep the panel header pickers (`src/lib/agent/SessionChoices.svelte`, `ModelChoice` for the model and `OptionSelect` for the effort) wired to `setSessionOption`, with no new UI. Verify: the panel shows the new value after a pick and the pickers of a new session start on it.

## 2. Tests and checks

- [x] 2.1 Add the unit test "keeps a changed model as the default for new sessions" in `src/lib/agent/store.test.ts`: after `setSessionOption('model', 'b')`, the last `agent_defaults_set` call carries `model: 'b'` and the stored `effort: 'high'`. Verify: `bunx vitest run src/lib/agent/store.test.ts` passes.
- [x] 2.2 Type-check the frontend. Verify: `bun run check` passes.

## Workflow follow-up

- Archive the change with `openspec archive remember-agent-model` once it is reviewed.
