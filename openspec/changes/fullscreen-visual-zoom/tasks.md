## 1. Zoom core

- [x] 1.1 `src/lib/zoom/zoom-math.ts`: fit scale, clamp, zoom toward a point; vitest
- [x] 1.2 `src/lib/zoom/zoom-store.svelte.ts`: `openZoom` / `closeZoom` and the shown content (image src or SVG markup with its size)
- [x] 1.3 `src/lib/zoom/ZoomViewer.svelte`: fullscreen overlay with wheel, drag, pinch, buttons (−, %, +, Fit, 100%, close), keys, backdrop click; mount it in `+layout.svelte`
- [x] 1.4 `src/lib/zoom/zoomable.ts`: delegated click action for `img` (not in a link) and drawn mermaid diagrams; vitest for the target picking

## 2. Surfaces

- [x] 2.1 Page preview (`PageEditor.svelte`) uses `zoomable`; zoom-in cursor on pictures and diagrams
- [x] 2.2 Agent messages (`agent/AgentMarkdown.svelte`) use `zoomable`
- [x] 2.3 Image attachment viewer: a click on the picture and a fullscreen button open the viewer; Fit / 100% button stays

## 3. Tests

- [x] 3.1 e2e (desktop): picture and diagram in the preview open, wheel and buttons zoom, Esc closes; linked picture does not open; image attachment fullscreen button
- [x] 3.2 e2e (phone): the viewer's buttons are on the screen and it closes
- [x] 3.3 `bun run check`, vitest, e2e for the touched specs pass
