# Design

## Context

`AgentStore.newSession` awaits `session_create` before changing `activeId`, so
the old feed stays visible during the slow call. The daemon answers in the
`starting` state, which the store already models as `starting`, but the feed
shows the generic "Ask the agent" hint while the feed is empty.

## Goals / Non-Goals

**Goals:**
- Immediate visual switch to the new chat on any new-session action.
- Spinner/label for both pending creation and `starting` state.
- Safe failure recovery to the previous session.

**Non-Goals:**
- Backend changes to session creation latency.
- Changing how other panels or sessions load.

## Decisions

- Add `creating: AgentKind | null` to `AgentStore`; set it and clear
  `activeId` synchronously at the start of `newSession`, before awaiting
  `session_create`. Capture the previous session id; restore it on failure.
- Keep the previous session in `sessions` and `eventsBySession` so restoring
  is instant and no data is lost. End the previous live session only once the
  new one exists, as today.
- `AgentPanel` passes `starting` (creating or `sessionState === 'starting'`)
  and the chosen agent to `AgentFeed`; when the feed is empty and starting it
  renders `BrainSpinner` and `Initializing <Agent>…` under the existing empty
  test id so existing "new session opened" checks remain valid.
- `AgentComposer` gets a `disabled` prop while `creating` is set, so a click
  cannot start a second session; once the session exists it is enabled and
  the existing queue handles a message written while starting.

## Risks / Trade-offs

- **Two rapid New session clicks** → `creating` guards a second create while
  the first is pending.
- **Vault switches while creating** → `setVault` resets `creating`/`busy`;
  the late answer is ignored by the existing vault check.
- **Failure restores old feed** → the old session was never removed from the
  store, so restoring its id is enough.
