# Proposal

## Why

Pinching on the touchpad over a canvas zooms the whole app interface instead
of the canvas board. The pinch arrives as Ctrl+wheel over a card, where Svelte
Flow ignores it (cards carry `nopan` while `panOnScroll` is on), so the
WebView's default Ctrl+wheel page zoom runs. The cards also lack
`touch-action: none`, so a touch pinch over a card can trigger the WebView's
own magnification.

## What Changes

- A pinch or Ctrl+wheel anywhere in the canvas viewer zooms the canvas board
  toward the pointer, never the app interface.
- The canvas area disables the WebView's native pinch zoom, including over
  cards.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `canvas-editor`: pinching or Ctrl+wheel in a canvas zooms the board, not
  the interface.

## Impact

- Frontend: `src/lib/viewers/canvas/CanvasEditor.svelte` and a pure zoom
  helper in `src/lib/viewers/canvas/flow.ts`.
- Tests: unit test for the viewport zoom maths, canvas e2e scenario for
  Ctrl+wheel over a card.
- No backend, CLI or vault format change.

## Non-goals

- Changing interface zoom hotkeys or the fullscreen visual zoom viewer.
- Pinch zoom outside canvas objects.
