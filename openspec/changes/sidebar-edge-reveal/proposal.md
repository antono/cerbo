# Proposal

## Why

When the left sidebar is hidden there is no way back except the toggle button
or a hotkey. OpenCode 2 desktop brings it back as soon as the pointer reaches
the left edge of the window.

## What Changes

- With the sidebar hidden, moving the pointer to the left edge of the app
  reveals it.
- The revealed sidebar slides in quickly (a short slide, not a flash) and
  covers the content area's full height below the window toolbar.
- Moving the pointer away hides it again, unless it was pinned open.
- The reveal respects the phone layout (no hover there).

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `sidebar-navigation`: the hidden sidebar is revealed at the left edge.

## Impact

- `src/lib/stores.svelte.ts` (visibility state, if it needs a transient flag)
- `src/routes/+layout.svelte` (the pointer listener and the sidebar class)
- `e2e/specs/vault/` (a scenario in the sidebar spec)

## Non-goals

- A new pinned/hover toggle in the sidebar header.
- The right panels.
