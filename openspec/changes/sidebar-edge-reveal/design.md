# Design

## Context

See proposal.md. The sidebar lives in `src/routes/+layout.svelte` (`.sidebar`,
with `sidebarEl` bound) and its visibility is app state. The phone layout has
its own drawer behavior.

## Goals / Non-Goals

**Goals:** an edge-reveal that feels like OpenCode 2 desktop.

**Non-Goals:** changing how the sidebar is pinned, or the right panels.

## Decisions

### D1: A hover zone, not a window-wide listener

A thin fixed strip at the left edge (about 8px wide, only while the sidebar
is hidden) gets the pointer; entering it sets a transient `sidebarPeek`
flag. The sidebar slides in and stays while the pointer is over it; leaving
it clears the flag. A pinned sidebar ignores the flag entirely.

### D2: Pointer events only

The strip is hidden behind `@media (hover: none)`, so phones never see it.

### D3: An overlay, not a docked panel

The peeked sidebar is positioned absolutely over `.app-shell` (like the narrow
tree drawer), out of the flex flow. Docking it would reflow the editor, and its
width comes from the stored width clamped to the window, not from
`dockedPanelWidths()` (which is 0 while the sidebar is hidden). It has no
resize handle while peeked.

## Risks / Trade-offs

- [The strip steals clicks near the left edge] → it is 8px wide and only exists while the sidebar is hidden.
- [Flicker when crossing the edge] → the flag clears on leaving the sidebar or the strip, not on every pointer move.
