# Tasks

## 1. Store

- [x] 1.1 Add `creating` state and clear `activeId` before awaiting `session_create` in `AgentStore.newSession`, restoring the previous session on failure; verify with store unit tests using a deferred command
- [x] 1.2 Update store tests to cover immediate transition, failure restoration and `starting` state; verify `bunx vitest run src/lib/agent/store.test.ts`

## 2. UI

- [x] 2.1 Pass `starting`/agent to `AgentFeed` and render `BrainSpinner` with "Initializing <Agent>…" in the empty starting state; disable sending while creating; verify unit/type checks
- [x] 2.2 Document the immediate initializing state in `docs/desktop.md`

## 3. Verification

- [x] 3.1 Run `bun run check` and targeted vitest suites; fix failures

## Workflow follow-up

- Propose archiving this change once the user agrees.
