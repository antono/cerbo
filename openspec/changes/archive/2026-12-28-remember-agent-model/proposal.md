# Proposal: Remember the last model and effort as the agent's default

## Why

The model and effort pickers of a session change that session only, so a
person who found the right model or effort has to choose it again in every
new session. The agent panel already stores defaults per agent; the choice
the person just made is the best candidate for them.

## What Changes

- Changing the model or effort of a session (the pickers under the agent
  panel header, `SessionChoices.svelte`) SHALL also store the value as that
  agent's default, merged with its other stored defaults, so new sessions
  start with the last chosen model and effort.
- The session itself is still changed first (`session_option_set`); the
  default is saved after it (`agent_defaults_set`), and a failure of either
  SHALL be shown as the panel's error.
- A unit test in `src/lib/agent/store.test.ts` covers it: a changed model
  keeps the stored effort and becomes the default.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `agent-sessions`: a new requirement that a model or effort chosen in a
  session is kept as the agent's default for its new sessions.

## Impact

- UI: `src/lib/agent/store.svelte.ts` (`setSessionOption`),
  `src/lib/agent/SessionChoices.svelte` (already showing the pickers).
- Daemon calls already in use: `session_option_set`, `agent_options`,
  `agent_defaults_set`.
- Tests: `src/lib/agent/store.test.ts`.

## Non-goals

- No new default-setting UI: the agent settings keep their own defaults
  section.
- No change to how defaults are applied when a session starts.
- No change for choices the agent does not offer (only model and effort are
  remembered).
