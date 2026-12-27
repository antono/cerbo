# Design

## Context

See `proposal.md` - Why. The agent panel already has model and effort
pickers (`src/lib/agent/SessionChoices.svelte`), a store method that changes
a session's option (`setSessionOption` in `src/lib/agent/store.svelte.ts`)
and daemon calls for a session's options (`session_option_set`) and an
agent's defaults (`agent_options`, `agent_defaults_set`). Defaults are
already applied by the daemon when a session starts.

## Goals / Non-Goals

**Goals:**

- The last model or effort picked for a session is the agent's default for
  its new sessions.
- The default is saved only after the session change succeeded.

**Non-Goals:**

- No new picker or settings UI.
- No change to how the daemon applies defaults at session start.
- No remembering of choices other than model and effort.

## Decisions

### D1: Save the default in the store, after the session change

`setSessionOption` first calls `session_option_set`; only then does it save
the default. A refused session change therefore never changes what new
sessions start with, and one error path covers both calls.
Alternative: a separate call from the picker's `onSet` - rejected because
it would duplicate the store's error handling and could save a default for
a change the agent refused.

### D2: Merge with the stored defaults instead of sending one value

The store reads `agent_options(agent)` and sends
`agent_defaults_set` with `{ ...defaults, [kind]: value }`, so switching the
model keeps the stored effort (and the other way round).
Alternative: send only the changed field - rejected because the daemon's
call replaces the whole default set.

### D3: Only model and effort are remembered

The choice's `kind` is checked against `model` and `effort`; any other
session option changes the session only.

## Risks / Trade-offs

- [Every model switch writes the defaults file] → The write is small and
  already debounced by the person's action; no batching is needed.
- [A default the agent later stops offering] → Already handled by the
  daemon, which skips a default the agent does not offer at session start.
