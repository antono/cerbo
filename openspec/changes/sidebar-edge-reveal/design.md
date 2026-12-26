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

### D4: A quick, solid slide

The peeked panel is its own `{#if}` branch with a Svelte `fly` transition
(150 ms, the default cubic-out easing): quick, but a glide instead of a
flash. `opacity: 1` keeps the panel solid while it travels — a fade would
show the page through the moving panel. While it slides, a leave is judged
by the settled width (`peekWidth`), not by the travelling live right edge,
so a fast move to the middle does not cut the reveal short.

### D5: Full height by stretch, not by percentage

The panel gets `top: 0; bottom: 0; height: auto` (not `.sidebar`'s
`height: 100%`): with both edges set, the panel stretches to the shell's
full height in every engine. A percentage height resolved short of it in
WebKitGTK and left a gap at the bottom through which the page showed.

## Risks / Trade-offs

- [The strip steals clicks near the left edge] → it is 8px wide and only exists while the sidebar is hidden.
- [Flicker when crossing the edge] → the flag clears on leaving the sidebar or the strip, not on every pointer move.
