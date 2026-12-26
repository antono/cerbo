# Tasks

## 1. Zoom the board, not the interface

- [x] 1.1 Add `zoomViewportAt` (and the pinch wheel factor) to `flow.ts` with a unit test.
- [x] 1.2 In `CanvasEditor.svelte`, intercept Ctrl/meta wheel in the capture phase on the canvas viewer root, prevent the WebView default, and zoom toward the pointer via Svelte Flow's viewport.
- [x] 1.3 Set `touch-action: none` on the canvas board so a touch pinch over cards cannot magnify the WebView.

## 2. Tests

- [x] 2.1 Add an e2e scenario in `canvas-viewer.e2e.ts`: a Ctrl+wheel event over a card is default-prevented and changes the board transform.
- [ ] 2.2 Run `bun run check`, vitest and the canvas e2e spec. (`bun run check` and the canvas unit test pass; the e2e spec waits for the checkout's e2e ports, busy with another run.)
