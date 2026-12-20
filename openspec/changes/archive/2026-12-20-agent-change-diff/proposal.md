## Why

The agent feed shows a "Changed: <title>" row for every page the agent wrote in a turn, but clicking it only opens the page as it is now. The person cannot see what the agent actually did to it without comparing by memory or digging in git.

## What Changes

- A `page_changed` session event carries the object's text before and after the write (`before`, `after`) when the object is a page or a memory and both texts are small enough.
- Clicking a "Changed:" row whose turn carries these texts opens the object in the main area as a read-only diff: the text from before the agent's first write in that turn to after its last one, removed words struck through in red, added words in green.
- A bar over the diff names it and has "Close diff", which brings back the normal editor on the same object. Opening any object closes the diff.
- Rows without texts (views, databases, a write of a too-large page, feeds written before this change) open the object as before.

## Capabilities

### Modified Capabilities
- `desktop-agent-panel`: "Changed pages are visible" gains the diff.
- `agent-sessions`: the `page_changed` event gains the texts.

## Impact

- Daemon: `cerboid/src/server.rs` (read the text around an agent's write), `cerboid/src/sessions/mod.rs`, `core/src/rpc/mod.rs` (`SessionEventBody::PageChanged`).
- Frontend: `src/lib/agent/feed.ts`, `src/lib/agent/AgentFeed.svelte`, `src/lib/agent/types.ts`, new `src/lib/ObjectDiff.svelte` and `src/lib/word-diff.ts`, `src/lib/stores.svelte.ts`, `src/routes/+page.svelte`.
- New dependency: `diff` (jsdiff) for the word diff; `nix/bun.nix` regenerated.
- e2e: `e2e/specs/vault/agent-panel.e2e.ts` (desktop and phone runs).
- Stored feeds grow by the texts of the changed pages; the 64 MiB feed limit is unchanged. Old feeds stay readable.
