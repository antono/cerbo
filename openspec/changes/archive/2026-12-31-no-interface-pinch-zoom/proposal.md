# Proposal: A touchpad pinch does not zoom the interface

## Why

Pinching on the touchpad scales the whole app (reported on 2026-12-30). On
Linux WebKitGTK handles the gesture natively and zooms its page: the web page
never sees an event, so `fix-canvas-pinch-zoom`, which waits for a Ctrl+wheel
event, does not get the pinch either.

## What Changes

- A touchpad pinch no longer zooms the interface, anywhere in the app.
- Over a canvas (and the other views that zoom on the wheel) it zooms that
  view toward the pointer.
- The interface zoom stays on its shortcuts and menu entries.

## Capabilities

### New Capabilities

- `touchpad-pinch`: what a pinch on the touchpad does.

### Modified Capabilities

None.

## Non-goals

- Pinches on a touch screen, and other platforms than Linux.

## Impact

- `src-tauri/src/pinch.rs` (Linux), `src/lib/touchpad-pinch.ts`,
  `src/routes/+layout.svelte`.
