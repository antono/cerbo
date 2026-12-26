# Design

## Context

Svelte Flow zooms on Ctrl+wheel/pinch only when its filter accepts the wheel
event. With `panOnScroll`, the filter rejects wheel events whose target is
inside `nopan`; every draggable node has `nopan`. The event then falls through
to the WebView, which uses Ctrl+wheel for whole-interface zoom. Touch-action
is only `none` on `.svelte-flow__pane`, not on cards.

## Goals / Non-Goals

**Goals:** pinch and Ctrl+wheel anywhere in the canvas viewer zoom the board
toward the pointer; the interface zoom never changes.

**Non-Goals:** the toolbar buttons, wheel panning, and other viewers.

## Decisions

### D1: Capture Ctrl+wheel on the canvas viewer

A non-passive `wheel` listener in the capture phase on the canvas viewer root
intercepts wheel events with `ctrlKey`/`metaKey`, calls `preventDefault()` and
`stopPropagation()`, and zooms with Svelte Flow's `getViewport` /
`setViewport`. Capturing on the root handles cards, edges and the background
before Svelte Flow or the WebView sees the event. The wheel factor matches
Svelte Flow's (`2 ** (-deltaY * 0.002)`), normalized for `deltaMode`.

### D2: Pure viewport zoom helper

`zoomViewportAt` in `flow.ts` computes the new viewport for a factor and a
point in canvas pixels, clamping to the board's 0.05–4 zoom range. Unit-tested
without a DOM, like the rest of `flow.ts`.

### D3: `touch-action: none` on the canvas area

Set `touch-action: none` on `.board` (covering cards as well as the pane) so
a touch pinch cannot trigger the WebView's native magnification; Svelte Flow
keeps handling two-touch pinch itself.

## Risks / Trade-offs

- [Ctrl+wheel over a card used to zoom the interface] → now it zooms the
  board, which is the documented canvas behaviour ("zoom with Ctrl+wheel, a
  pinch").
- [The root listener also catches Ctrl+wheel over the toolbar] → it zooms the
  board toward the clamped pointer/board edge, still never the interface.
