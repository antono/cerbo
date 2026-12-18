# Proposal

## Why

The agent composer puts the open page into every message as a context chip.
The person did not choose it, has to remove it each time it is not wanted, and
cannot give the agent just the passage they mean: the only way to point at
something is `@` with a whole page. Context should be what the person picked,
and picking should work from where the thing is: a passage in a note, a
passage in the agent's own answer, an object in the tree.

## What Changes

- **BREAKING (behaviour):** the open page is no longer added to the message.
  A new message starts with no context; only what the person adds is sent.
- Selecting text in a note (editor or preview) or in the agent chat and
  right-clicking it offers **Add to chat context**. The passage becomes a
  quote chip in the composer and is sent to the agent as a quote, with the
  title and `cerbo://` IRI of the page it came from (a passage from the chat
  names the chat as its source).
- Right-clicking a page or any other object in the tree (All notes and views)
  offers **Add to chat context**; the object becomes a chip like an `@`
  mention.
- Adding context shows the Agent tab of the right panel and focuses the
  composer.
- `PageRef` (RPC, events, queue) gains an optional `quote`; cerboid sends a
  context entry with a quote as a text block, not as the page.

## Capabilities

### Modified Capabilities

- `desktop-agent-panel`: the composer's context is chosen, not automatic.
- `agent-sessions`: a context entry may carry a quote.
- `object-tree`: the row menu of an object offers Add to chat context.

## Non-goals

- No quote from other panels (backlinks, SPARQL console, database cells).
- No floating button over a selection; the entry is in the right-click menu
  (on Android the long press that selects text also opens the menu).
- No per-session memory of chips: chips belong to the composer, as `@` chips do.

## Impact

- `core/src/rpc/mod.rs` (`PageRef.quote`), `cerboid/src/sessions/mod.rs`
  (`build_prompt`, transcript).
- `src/lib/agent/` (composer, a shared context store, types, feed chips),
  `src/lib/PageList.svelte`, `src/lib/tree-menu.ts`, a selection menu in the
  layout, `PageEditor.svelte` / `AgentFeed.svelte` marked as quote sources.
- e2e: desktop and phone specs for each way of adding context.
