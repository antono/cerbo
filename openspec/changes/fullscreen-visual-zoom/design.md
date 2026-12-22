## Context

Pictures reach three surfaces: the page preview (`PageEditor.svelte`, HTML from `markdown/render.ts`), the agent's messages (`agent/AgentMarkdown.svelte`, the same renderer) and the image attachment viewer (`viewers/image/ImageViewer.svelte`). Mermaid blocks in the first two are drawn by `mermaid-plugin.ts` into `<div class="mermaid-diagram">` as inline SVG; a failed one carries `data-mermaid-error`. The preview re-renders its HTML often, so per-element listeners would be lost. App hotkeys are one bubble-phase `keydown` listener on `window` in `+layout.svelte`; dialogs take the keyboard with a capture-phase listener.

## Goals / Non-Goals

**Goals:**
- One fullscreen viewer, opened from all three surfaces, for pictures and diagrams.
- Wheel, pinch, drag, buttons and keys; sharp diagrams at any zoom.
- Works on the phone (touch, buttons on screen).

**Non-Goals:**
- The Write mode's image widgets (not asked for).
- Galleries (next/previous picture), rotation, download.
- Canvas cards and other objects.

## Decisions

- **One overlay, mounted once.** A small store (`zoom/zoom-store.svelte.ts`) holds what is shown; `ZoomViewer.svelte` is mounted in `+layout.svelte` and renders when the store is set. Surfaces only call `openZoom(content)`. Alternative: a viewer per surface — three copies of the same gestures.
- **Delegated click (`zoomable` action).** The action listens on the surface root and finds the clicked `img` (not inside an `a`) or the `.mermaid-diagram` holding an `svg` (not `data-mermaid-error`). This survives the preview replacing its HTML. The image viewer calls `openZoom` directly.
- **Content is copied, not moved.** An image is shown by its `src`; a diagram by its SVG markup, with its natural size taken from the `viewBox`. The page underneath is untouched.
- **Zoom by size, not by `transform: scale`.** The content box is given width and height `natural × scale` and moved with `translate`. A bitmap scale would blur the SVG in WebKitGTK; resizing makes the SVG redraw sharp, and an `img` looks the same either way.
- **Pure zoom maths** (`zoom/zoom-math.ts`): fit scale, clamp to 0.1–10, zoom toward a point keeping it fixed. Unit-tested without a DOM.
- **Pointer Events for drag and pinch.** One pointer pans; two pointers zoom by the change in their distance around their midpoint. `touch-action: none` on the stage stops the WebView's own page zoom.
- **Keyboard.** A capture-phase `keydown` listener handles Esc, `+`/`=`, `-`, `0` and stops every other key from reaching the app's hotkeys while open.

## Risks / Trade-offs

- [A very large zoom of a big SVG is slow to redraw] → the zoom is capped at 1000%.
- [A click on a picture used to do nothing in the preview; now it opens the viewer] → that is the feature; a picture inside a link keeps following the link.
- [The image viewer's click used to switch Fit / 100%] → the button still does; the click now opens fullscreen.
