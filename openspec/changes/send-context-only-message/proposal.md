## Why

A comment on a passage (or any context chip) is often the whole message: the
comment already says what the agent should do. Today the Send button stays
disabled until the person also types some text, so they have to type a
filler word just to send the chip.

## What Changes

- The composer can send when its text is empty but it holds at least one
  context chip; the chips are then the whole message.
- The daemon leaves out the empty text block, so the agent gets only the
  context blocks (and the note about what is open).
- A sent or waiting message without text shows only its context.

## Capabilities

### New Capabilities

### Modified Capabilities

- `desktop-agent-panel`: the Composer requirement allows a message made of
  context alone.

## Impact

- `src/lib/agent/composer.ts` (`canSend`), `AgentComposer.svelte`,
  `AgentFeed.svelte`.
- `cerboid/src/sessions/mod.rs` (`build_prompt`).
